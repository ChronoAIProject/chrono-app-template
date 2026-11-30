import { ObjectId } from 'mongodb';
import { IdentityError, matchesBrowserSubject } from './identity.mjs';

const pageSize = 20;
const limit = { title: 160, body: 16000, reply: 2000, comments: 1000 };
const fail = (status, code) => { throw new IdentityError(status, code); };
const missing = () => fail(404, 'not_found');
const deny = () => fail(403, 'forbidden');
const conflict = () => fail(409, 'visibility_conflict');
const noComments = { comments: 0 };
const exposedAuthor = actor => ({ subject: actor.subject, name: actor.name ?? null });
const own = (actor, author) => actor != null && actor.subject === author.subject;

function objectId(value) {
  if (!value || !/^[a-f0-9]{24}$/.test(value)) missing();
  return new ObjectId(value);
}

async function jsonBody(request, allowed) {
  if (request.headers['content-type']?.split(';')[0].trim().toLowerCase() !== 'application/json') fail(415, 'expected_json');
  const chunks = [];
  let size = 0;
  for await (const chunk of request) {
    size += chunk.length;
    if (size > 128 * 1024) fail(413, 'body_too_large');
    chunks.push(chunk);
  }
  let data;
  try { data = JSON.parse(Buffer.concat(chunks).toString('utf8')); } catch { fail(400, 'invalid_json'); }
  if (!data || Array.isArray(data) || typeof data !== 'object' || Object.keys(data).some(k => !allowed.includes(k))) fail(400, 'invalid_input');
  return data;
}

function string(value, max) {
  if (typeof value !== 'string' || !value.trim() || [...value].length > max || /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/u.test(value)) fail(400, 'invalid_input');
  return value.trim();
}

function visibilityFor(ownerType, value) {
  if (value !== 'public' && value !== (ownerType === 'organization' ? 'internal' : 'private')) fail(400, 'invalid_visibility');
  return value;
}

function page(items) {
  const more = items.length > pageSize;
  const rows = items.slice(0, pageSize);
  return { rows, nextCursor: more ? String(rows.at(-1)._id ?? rows.at(-1).id) : null };
}

function rights(actor, thread, role) {
  const personalOwner = thread.ownerType === 'personal' && actor?.subject === thread.ownerId;
  const manager = personalOwner || role === 'admin';
  const contributor = role === 'member' || role === 'admin';
  const write = actor?.kind === 'browser';
  const edit = Boolean(write && (manager || (contributor && own(actor, thread.author))));
  return {
    read: thread.visibility === 'public' || personalOwner || Boolean(role),
    edit, delete: edit, changeVisibility: Boolean(write && manager),
    comment: Boolean(write && (thread.visibility === 'public' || personalOwner || contributor)),
    moderate: Boolean(write && manager),
  };
}

function threadView(thread, access) {
  const { _id, comments, ...data } = thread;
  const { read, moderate, ...permissions } = access;
  return { ...data, id: _id.toHexString(), permissions };
}

function replyView(comment, actor, access) {
  const edit = access.comment && own(actor, comment.author);
  return { ...comment, permissions: { edit, delete: edit || access.moderate } };
}

export function discussionRoutes({ store, auth, discovery }) {
  return async (request, response, send) => {
    const url = new URL(request.url, 'http://local');
    const method = request.method;
    const write = method !== 'GET';
    const actor = await auth.actor(request, { write });
    const browserSubject = actor ? (actor.kind === 'browser' ? actor.subject : undefined) : null;
    if (!matchesBrowserSubject(request, browserSubject, discovery)) fail(409, 'account_changed');
    if (write && !actor) fail(401, 'sign_in_required');

    if (url.pathname === '/api/v1/discussions/context') {
      if (method !== 'GET') fail(405, 'method_not_allowed');
      let organizations = [], organizationsError = null;
      try { if (actor) organizations = await auth.organizations(actor); }
      catch (error) {
        if (!(error instanceof IdentityError)) throw error;
        organizationsError = error.message;
      }
      return send(200, { actor, organizations, organizationsUnavailable: Boolean(organizationsError), organizationsError });
    }

    const match = /^\/api\/v1\/threads(?:\/([a-f0-9]{24})(?:\/(comments)(?:\/([a-f0-9]{24}))?)?)?$/.exec(url.pathname);
    if (!match) missing();
    const [, threadId, commentRoute, commentId] = match;
    const roles = new Map();
    function currentRole(orgId) {
      if (!roles.has(orgId)) roles.set(orgId, auth.role(actor, orgId));
      return roles.get(orgId);
    }
    async function accessFor(thread) {
      let role = null;
      if (actor && thread.ownerType === 'organization') {
        try { role = await currentRole(thread.ownerId); }
        catch (error) {
          // Public reading and commenting are independent of organization membership.
          if (thread.visibility !== 'public' || !(error instanceof IdentityError)) throw error;
        }
      }
      return rights(actor, thread, role);
    }

    const threads = await store.threads();
    const cursor = url.searchParams.get('before');
    if (cursor != null) objectId(cursor);

    if (!threadId) {
      if (method === 'GET') {
        const space = url.searchParams.get('space') ?? 'public';
        let filter;
        if (space === 'public') filter = { visibility: 'public' };
        else {
          if (!actor) fail(401, 'sign_in_required');
          if (space === 'personal') filter = { ownerType: 'personal', ownerId: actor.subject };
          else if (space === 'organization') {
            const orgId = url.searchParams.get('orgId');
            if (!orgId || !await currentRole(orgId)) missing();
            filter = { ownerType: 'organization', ownerId: orgId };
          } else fail(400, 'invalid_space');
        }
        if (cursor) filter._id = { $lt: objectId(cursor) };
        const { rows, nextCursor } = page(await threads.find(filter, { projection: { comments: 0, body: 0 } }).sort({ _id: -1 }).limit(pageSize + 1).toArray());
        const views = rows.map(({ _id, ...summary }) => ({ id: _id.toHexString(), ...summary }));
        return send(200, { threads: views, nextCursor });
      }
      if (method !== 'POST') fail(405, 'method_not_allowed');
      const input = await jsonBody(request, ['ownerType', 'orgId', 'visibility', 'title', 'body']);
      const { ownerType } = input;
      if (!['personal','organization'].includes(ownerType)) fail(400, 'invalid_owner');
      let ownerId = actor.subject, role = null;
      const organization = ownerType === 'organization';
      const visibility = visibilityFor(ownerType, input.visibility ?? (organization ? 'internal' : 'private'));
      if (organization) {
        ownerId = string(input.orgId, 128);
        role = await currentRole(ownerId);
        if (role !== 'admin' && (role !== 'member' || visibility === 'public')) deny();
      } else if (input.orgId !== undefined) fail(400, 'invalid_owner');
      const now = new Date();
      const thread = { _id: new ObjectId(), ownerId, ownerType, visibility, author: exposedAuthor(actor),
        title: string(input.title, limit.title), body: string(input.body, limit.body),
        createdAt: now, updatedAt: now, comments: [], commentCount: 0 };
      await threads.insertOne(thread);
      return send(201, { thread: threadView(thread, rights(actor, thread, role)) });
    }

    const _id = objectId(threadId);
    let projection = noComments;
    if (commentId) projection = { comments: { $elemMatch: { id: commentId } }, ownerType: 1, ownerId: 1, visibility: 1, author: 1, commentCount: 1 };
    else if (commentRoute && method === 'GET') {
      projection = { ownerType: 1, ownerId: 1, visibility: 1, author: 1, commentCount: 1,
        comments: { $slice: [{ $sortArray: { input: { $filter: { input: '$comments', as: 'c',
          cond: cursor ? { $lt: ['$$c.id', cursor] } : true } }, sortBy: { id: -1 } } }, pageSize + 1] } };
    }
    const thread = await threads.findOne({ _id }, { projection });
    if (!thread) missing();
    const access = await accessFor(thread);
    if (!access.read) missing();
    if (method === 'DELETE' && url.searchParams.has('expectedVisibility') &&
        url.searchParams.get('expectedVisibility') !== thread.visibility) conflict();
    const current = { _id, visibility: thread.visibility };
    if (!commentRoute) {
      if (method === 'GET') return send(200, { thread: threadView(thread, access) });
      if (method === 'DELETE') {
        if (!access.delete) deny();
        if (!(await threads.deleteOne(current)).deletedCount) conflict();
        return send(204);
      }
      if (method !== 'PATCH') fail(405, 'method_not_allowed');
      if (!access.edit) deny();
      const input = await jsonBody(request, ['title','body','visibility','expectedVisibility']);
      if (input.expectedVisibility !== thread.visibility) conflict();
      if (Object.keys(input).length <= 1) fail(400, 'invalid_input');
      const set = { updatedAt: new Date() };
      for (const field of ['title','body']) if (field in input) set[field] = string(input[field], limit[field]);
      if ('visibility' in input && input.visibility !== thread.visibility) {
        if (!access.changeVisibility) deny();
        set.visibility = visibilityFor(thread.ownerType, input.visibility);
        if (set.visibility === 'public') current.commentCount = 0;
      }
      const updated = await threads.findOneAndUpdate(current, { $set: set }, { returnDocument:'after', projection: noComments });
      if (!updated) conflict();
      return send(200, { thread: threadView(updated, await accessFor(updated)) });
    }

    if (!commentId && method === 'GET') {
      const { rows, nextCursor } = page(thread.comments);
      return send(200, { comments: rows.map(c => replyView(c,actor,access)), nextCursor });
    }
    if (!commentId && method === 'POST') {
      if (!access.comment) deny();
      const input = await jsonBody(request, ['body','expectedVisibility']);
      if (input.expectedVisibility !== thread.visibility) conflict();
      const now = new Date();
      const comment = { id: new ObjectId().toHexString(), author: exposedAuthor(actor),
        body: string(input.body, limit.reply), createdAt: now, updatedAt: now };
      current.commentCount = { $lt: limit.comments };
      const updated = await threads.updateOne(current, { $push: { comments: comment }, $inc: { commentCount: 1 } });
      if (!updated.matchedCount) {
        if (thread.commentCount >= limit.comments) fail(409, 'thread_full');
        conflict();
      }
      return send(201, { comment: replyView(comment,actor,access) });
    }
    if (!commentId || !['PATCH','DELETE'].includes(method)) fail(405, 'method_not_allowed');
    const comment = thread.comments?.[0];
    if (!comment) missing();
    const permitted = replyView(comment,actor,access).permissions;
    current['comments.id'] = commentId;
    if (method === 'DELETE') {
      if (!permitted.delete) deny();
      if (!(await threads.updateOne(current, { $pull: { comments: { id: commentId } }, $inc: { commentCount:-1 } })).matchedCount) conflict();
      return send(204);
    }
    if (!permitted.edit) deny();
    const input = await jsonBody(request, ['body','expectedVisibility']);
    if (input.expectedVisibility !== thread.visibility) conflict();
    comment.body = string(input.body, limit.reply);
    comment.updatedAt = new Date();
    if (!(await threads.updateOne(current, { $set: { 'comments.$.body': comment.body, 'comments.$.updatedAt':comment.updatedAt } })).matchedCount) conflict();
    return send(200, { comment: replyView(comment,actor,access) });
  };
}
