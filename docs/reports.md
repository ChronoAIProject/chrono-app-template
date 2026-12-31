# Enable discussion reports for an organization

[简体中文](reports.zh.md) · [Other workspace modules](workspace.md) · [Organization permissions](../api/README.md#organization-permissions)

**Agent tasks** lets a member or a NyxID agent request a discussion report. When the owner runs it, MongoDB counts threads, replies and unanswered threads in the deployment organization. The application receives counts only. The operation makes no model calls.

## From Studio to deployment

1. Open `/en/studio`. Enter a public name of 1–80 characters with no control characters or surrounding whitespace. Keep the existing permission namespace. Check the name, layout, palette, modules and review flow in the desktop and mobile previews. Previewing a draft starts no tasks and grants no access.
2. Select **Agent tasks**. **Require approval** and **Show cost details** can be selected independently. Both require tasks. All flags default to off. Studio blocks invalid exports. The browser saves only valid drafts and ignores saved drafts after changes to the deployed name, layout, palette, namespace or flags. **Undo** restores up to 30 edits on this page. **Reset** restores the current deployed values.
3. Choose **Inspect app.config.json**. The export contains only the name, permission namespace, layout, palette and optional module flags. Keep secrets, sessions, organization IDs and personal data out of the public name. Replace the root `app.config.json` with the download or merge these flags into your existing `modules` object.

```json
{
  "modules": {
    "tasks": true,
    "approvals": true,
    "costs": true
  }
}
```

4. Configure [browser sign-in](../api/oauth.md) in a test environment. Set the API's `NYXID_ORG_ID` to the deployment organization. Enabling tasks without this value prevents the API from starting. Deploy matching Web and API versions with the same settings and database on all replicas. Check `/api/app` and look for the three operations below in `/api/nyxid/openapi.json`. For external agents, [register the connection and refresh discovery](../api/README.md).
5. As an organization administrator, open **Account → Organization permissions** and select `agent.discussion-report`. Browser roles, personal agent roles and service account grants start empty. For a test, grant browser access to members and administrators. Grant personal Agent Key roles separately if needed. If approval is required, ensure another authorized administrator can review. Turning on the flag never writes grants.

## Submit, review and run

```text
Browser or agent -> verify identity, organization and policy -> create request
     |-- approval on  -> pending -> another administrator approves -> ready
     |                         |-> administrator rejects -> rejected
     |-- approval off -------------------------------------------> ready
Owner -> recheck access -> run a ready request -> succeeded or failed receipt
Owner -> cancel a pending or ready request -> cancelled receipt
```

| Operation | Endpoint | How to call it |
| --- | --- | --- |
| `listDiscussionReports` | `GET /api/v1/agent/tasks` | Your own requests and eligible pending reviews, up to 20 per page. Pass the last `nextCursor` as `before` for older requests. |
| `createDiscussionReport` | `POST /api/v1/agent/tasks` | Send a `requestId` of 12 random bytes encoded as 24 lowercase hex digits and a `range`. A new request returns 201. |
| `actOnDiscussionReport` | `POST /api/v1/agent/tasks/{id}/actions` | Use the task `id` in the receipt. Send only `action`. Choose `approve`, `reject`, `cancel` or `run` according to current `permissions`. Approval leaves execution to the owner. |

- `week` and `month` count threads created in the 7 or 30 days before execution. `all` covers all time. Replies are the current totals for those threads. Reports include internal and public threads of the deployment organization and exclude personal threads and other organizations.
- Browser writes require a same-origin session. A personal proxy supplies a fresh signed identity and a matching forwarded access or delegation credential for each call. The API applies the same resource rules and checks current grants for each channel. Automated callers must also meet configured claim conditions. An organization identity cannot approve on someone's behalf.
- A direct service account bearer token requires an explicit grant in the organization and the `<permissionNamespace>:agent.discussion-report` scope. Service accounts cannot review or take over personal tasks. See the [HTTP reference](../api/src/task-openapi.json).
- With `costs` enabled, the estimate is one local report. Only a successful run has actual usage. External fees are USD 0, excluding hosting and database costs. Disabling costs omits the `cost` field. There is no provider invoice. Define pricing, charging, idempotency and reconciliation separately before adding paid operations.

## Retry, verify and roll back

After a lost creation response, reuse the same principal, request ID and range. A retained duplicate returns 200 and `replayed: true`. Changing the range returns 409. Refresh after an action conflict and compare the task ID, history and trace IDs. A denied response carries an `X-Request-ID` for server logs. A failed aggregate produces a `failed` receipt. Create a new request after recovery. If the receipt write itself fails, read the current state first. Concurrent calls can repeat a read-only calculation, but only one transition from the same stored state can commit.

Use two test accounts at `/en/tasks`. Verify a denial before granting access. Submit as a member, approve as a different administrator, then refresh and run as the member. Read the same receipt via the proxy. Reject and cancel two other requests and verify both have no actual usage. Revoke the role and verify the next request is denied. See the [API tests](../api/tests/reports.rs) and [Web tests](../web/src/reports.test.ts).

MongoDB keeps the principal, channel, time, trace IDs and aggregate in `workspaceTasks` for 30 days. The API hides expired records immediately. A TTL index removes them asynchronously. Settle pending work before changing approval rules. A change cannot bypass an earlier review requirement. Cancel and resubmit any incompatible request. To retire the module, revoke grants first, disable all three flags and roll out to every API replica. Disabling removes navigation, task routes and discovery. Stored grants persist and become effective on re-enabling.
