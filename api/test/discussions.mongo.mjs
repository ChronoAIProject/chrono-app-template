import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { once } from 'node:events';
import { test } from 'node:test';
import { createApi } from '../src/app.mjs';
import { discussionMongo } from '../src/discussion-store.mjs';
import { IdentityError } from '../src/identity.mjs';

const threads = '/api/v1/threads';
const orgId = '4b5312bb-4397-4fca-b639-35b17b0876e3';
const outsider = 'outsider';
const profile = { name: 'Discussion tests', layout: 'workspace', theme: 'nyx' };

async function application(t) {
  assert.ok(process.env.TEST_MONGODB_URI, 'Set TEST_MONGODB_URI to a test MongoDB server');
  const databaseName = 'discussion_test_' + randomUUID().replaceAll('-', '');
  const env = { MONGODB_URI: process.env.TEST_MONGODB_URI, MONGODB_DATABASE: databaseName };
  const memberships = new Map([['admin', 'admin'], ['writer', 'member'], ['reviewer', 'viewer']]);
  let orgOffline = false;
  let roleChecks = 0;
  const auth = {
    async actor(req) {
      const subject = req.headers['x-test-subject'];
      return subject ? { subject, name: subject.toUpperCase(), kind: 'browser' } : null;
    },
    async role(actor, id) {
      roleChecks += 1;
      if (orgOffline) throw new IdentityError(503, 'organization_unavailable');
      return id === orgId ? memberships.get(actor?.subject) ?? null : null;
    },
    async organizations(actor) {
      if (orgOffline) throw new IdentityError(503, 'organization_unavailable');
      const role = memberships.get(actor?.subject);
      return role ? [{ id: orgId, name: 'Local organization', role }] : [];
    },
  };
  let store, server, origin;
  async function start() {
    store = discussionMongo(env);
    server = createApi(profile, env, undefined, undefined, { auth, store });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    origin = 'http://127.0.0.1:' + server.address().port;
  }
  async function stop() {
    await new Promise((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await store.close();
  }
  async function call(path, subject, method = 'GET', input, expectedSubject) {
    const headers = { Accept: 'application/json' };
    if (expectedSubject !== undefined) headers['X-Chrono-Expected-Subject'] = encodeURIComponent(expectedSubject);
    if (subject) headers['x-test-subject'] = subject;
    if (input !== undefined) headers['Content-Type'] = 'application/json';
    const response = await fetch(origin + path, { method, headers, body: JSON.stringify(input) });
    return { status: response.status, json: response.status === 204 ? null : await response.json() };
  }
  async function expect(status, path, ...args) {
    const response = await call(path, ...args);
    assert.equal(response.status, status, JSON.stringify({ path, expected: status, actual: response }));
    return response.json;
  }
  async function post(subject, visibility, title = 'Topic', ownerType = 'personal') {
    const value = { ownerType, title, visibility, body: 'Opening description' };
    if (ownerType === 'organization') value.orgId = orgId;
    const { thread } = await expect(201, threads, subject, 'POST', value);
    return threads + '/' + thread.id;
  }
  await start();
  t.after(async () => {
    try {
      const db = await store.database();
      assert.equal(db.databaseName, databaseName);
      await db.dropDatabase();
    } finally {
      await stop();
    }
  });
  return {
    call, expect, post, memberships,
    get roleChecks() { return roleChecks; },
    offline() { orgOffline = true; },
    async restart() { await stop(); await start(); },
  };
}

test('expected audience and account bind assistant reads, deletes and writes to the actual browser subject', async t => {
  const app = await application(t);
  const path = await app.post('owner', 'private');
  await app.expect(200, path, 'owner', 'GET', undefined, 'owner');
  await app.expect(409, path, 'owner', 'GET', undefined, 'someone-else');
  await app.expect(409, path, 'owner', 'GET', undefined, '');
  await app.expect(404, path, undefined, 'GET', undefined, '');
  const feed = threads + '?space=personal';
  await app.expect(409, feed, undefined, 'GET', undefined, 'owner');
  await app.expect(409, path, 'owner', 'DELETE', undefined, 'previous-account');
  await app.expect(409, path + '?expectedVisibility=public', 'owner', 'DELETE', undefined, 'owner');
  await app.expect(200, path, 'owner');
  await app.expect(204, path + '?expectedVisibility=private', 'owner', 'DELETE', undefined, 'owner');
});

test('personal discussions persist across an API restart and replies inherit thread access', async t => {
  const app = await application(t);
  const privatePath = await app.post('owner', 'private');
  await app.expect(404, privatePath);
  await app.expect(404, privatePath + '/comments', outsider);
  await app.expect(404, privatePath, outsider, 'PATCH', { title: 'Untrusted change', expectedVisibility: 'private' });
  await app.expect(404, privatePath, outsider, 'DELETE');
  const personal = await app.expect(200, threads + '?space=personal', 'owner');
  assert.deepEqual(personal.threads.map(item => item.id), [privatePath.split('/').at(-1)]);
  await app.expect(200, privatePath, 'owner', 'PATCH', { title: 'Revised topic', expectedVisibility: 'private' });
  const commentPath = privatePath + '/comments';
  const reply = (await app.expect(201, commentPath, 'owner', 'POST', { body: 'Private reply', expectedVisibility: 'private' })).comment;
  assert.equal(reply.author.subject, 'owner');
  await app.restart();
  assert.equal((await app.expect(200, privatePath, 'owner')).thread.title, 'Revised topic');
  assert.deepEqual((await app.expect(200, commentPath, 'owner')).comments.map(row => row.body), ['Private reply']);
  const replyPath = commentPath + '/' + reply.id;
  await app.expect(200, replyPath, 'owner', 'PATCH', { body: 'Revised reply', expectedVisibility: 'private' });
  assert.equal((await app.expect(200, commentPath, 'owner')).comments[0].body, 'Revised reply');
  const previouslyPrivate = await app.call(privatePath, 'owner', 'PATCH', { visibility: 'public', expectedVisibility: 'private' });
  assert.equal(previouslyPrivate.status, 409);
  await app.expect(204, replyPath, 'owner', 'DELETE');
  assert.equal((await app.expect(200, privatePath, 'owner')).thread.commentCount, 0);
  await app.expect(204, privatePath, 'owner', 'DELETE');
  await app.expect(404, privatePath, 'owner');
  await app.expect(404, commentPath, 'owner');
});

test('public discussions allow comments from another person without transferring edit or deletion rights', async t => {
  const app = await application(t);
  const path = await app.post('owner', 'public');
  const guest = (await app.expect(200, path)).thread;
  assert.equal(guest.permissions.edit, false);
  assert.equal(guest.permissions.comment, false);
  await app.expect(401, path + '/comments', undefined, 'POST', { body: 'guest reply', expectedVisibility: 'public' });
  const firstReply = await app.expect(201, path + '/comments', 'one', 'POST', { body: 'First reply', expectedVisibility: 'public' });
  const reply = path + '/comments/' + firstReply.comment.id;
  await app.expect(403, path, 'one', 'DELETE');
  await app.expect(403, path, 'one', 'PATCH', { body: 'Taking over', expectedVisibility: 'public' });
  await app.expect(403, reply, 'two', 'PATCH', { body: 'Edited by someone else', expectedVisibility: 'public' });
  await app.expect(403, reply, 'two', 'DELETE');
  assert.equal((await app.expect(200, path + '/comments')).comments[0].body, 'First reply');
  await app.expect(204, reply, 'one', 'DELETE');
});

test('organization membership isolates internal conversations and preserves public reads during provider faults', async t => {
  const app = await application(t);
  const hidden = await app.post('writer', 'internal', 'Internal topic', 'organization');
  const published = await app.post('admin', 'public', 'Public topic', 'organization');
  await app.expect(200, hidden, 'reviewer');
  await app.expect(404, hidden, outsider);
  await app.expect(404, hidden);
  await app.expect(403, hidden, 'writer', 'PATCH', { visibility: 'public', expectedVisibility: 'internal' });
  await app.expect(403, hidden + '/comments', 'reviewer', 'POST', { body: 'Viewer reply', expectedVisibility: 'internal' });
  await app.expect(403, threads, 'writer', 'POST', { title: 'Unapproved', body: 'Should stay hidden', ownerType: 'organization', orgId, visibility: 'public' });
  assert.deepEqual((await app.expect(200, threads + '?space=public')).threads.map(row => row.title), ['Public topic']);
  app.memberships.delete('reviewer');
  await app.expect(404, hidden, 'reviewer');
  app.offline();
  const detail = (await app.expect(200, published, outsider)).thread;
  assert.equal(detail.permissions.edit, false);
  assert.equal(detail.permissions.changeVisibility, false);
  assert.equal(detail.permissions.delete, false);
  const before = app.roleChecks;
  const { threads: publicRows } = await app.expect(200, threads + '?space=public', outsider);
  assert.deepEqual(publicRows.map(row => row.title), ['Public topic']);
  assert.equal(app.roleChecks, before, 'A public feed read must not depend on the membership provider');
  assert.equal(Object.hasOwn(publicRows[0], 'body'), false);
  assert.equal(Object.hasOwn(publicRows[0], 'permissions'), false);
  assert.equal((await app.call(hidden, 'writer')).status, 503);
});

test('publishing an internal thread and posting an internal-only comment cannot both succeed', async t => {
  const app = await application(t);
  const path = await app.post('admin', 'internal', 'Visibility race', 'organization');
  const replies = path + '/comments';
  const internal = { body: 'Internal-only note', expectedVisibility: 'internal' };
  const [publish, comment] = await Promise.all([
    app.call(path, 'admin', 'PATCH', { visibility: 'public', expectedVisibility: 'internal' }),
    app.call(replies, 'writer', 'POST', internal),
  ]);
  if (publish.status === 200) {
    assert.equal(comment.status, 409);
    assert.deepEqual((await app.expect(200, replies)).comments, []);
    await app.expect(409, replies, 'writer', 'POST', internal);
  } else {
    assert.equal(publish.status, 409);
    assert.equal(comment.status, 201);
    await app.expect(404, replies);
    assert.equal((await app.expect(200, replies, 'admin')).comments[0].body, internal.body);
  }
});

test('a stale thread editor cannot add internal-only text after an organization admin publishes', async t => {
  const app = await application(t);
  const path = await app.post('writer', 'internal', 'Shared topic', 'organization');
  const { thread } = await app.expect(200, path, 'writer');
  const audienceAtOpen = thread.visibility;
  await app.expect(200, path, 'admin', 'PATCH', { visibility: 'public', expectedVisibility: audienceAtOpen });
  await app.expect(409, path, 'writer', 'PATCH', { body: 'Internal draft', expectedVisibility: audienceAtOpen });
  assert.equal((await app.expect(200, path)).thread.body, thread.body);
});

test('thread and comment cursor pagination return every visible item exactly once', async t => {
  const app = await application(t);
  const titles = Array.from({ length: 21 }, (_, i) => 'Public topic ' + i);
  let lastPath;
  for (const title of titles) lastPath = await app.post('owner', 'public', title);
  await app.post('owner', 'private', 'Never public');
  const feed = threads + '?space=public';
  const page1 = await app.expect(200, feed);
  assert.equal(page1.threads.length, 20);
  assert.match(page1.nextCursor, /^[a-f\d]{24}$/);
  const page2 = await app.expect(200, feed + '&before=' + page1.nextCursor);
  assert.equal(page2.nextCursor, null);
  assert.deepEqual([...page1.threads, ...page2.threads].map(row => row.title), titles.toReversed());
  const comments = lastPath + '/comments';
  const bodies = titles.map((_, i) => 'Reply ' + i);
  for (const body of bodies) await app.expect(201, comments, 'writer', 'POST', { body, expectedVisibility: 'public' });
  const firstReplies = await app.expect(200, comments);
  assert.equal(firstReplies.comments.length, 20);
  assert.match(firstReplies.nextCursor, /^[a-f\d]{24}$/);
  const remaining = await app.expect(200, comments + '?before=' + firstReplies.nextCursor);
  assert.equal(remaining.nextCursor, null);
  assert.deepEqual([...firstReplies.comments, ...remaining.comments].map(row => row.body), bodies.toReversed());
});
