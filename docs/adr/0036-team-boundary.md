# 0036. What is prepared for teams, and what is not built

Status: accepted (2026-12-22)

## Context

Lumen is built for one person on one computer. The same server can also run for several people with API keys, access groups and roles (ADR 0018). Real team use needs more. Building it now would slow down the single-user product, but some choices in the data model are expensive to change later.

## Decision

**Prepared now**

- Every new table carries a workspace and `created_by`, as set out in ADR 0027.
- New store functions take the workspace as an argument and never return rows of another one.
- Access is decided by the existing roles and groups in `crates/lumen-server/src/access.rs`, not by separate checks in each route.
- Secrets sit behind one small interface, so that another secret store can replace the default one.
- Permissions for actions are rows, not code, so that a policy can add rows.

**Not built**

- user accounts, teams and single sign-on;
- more than one workspace in a database;
- sharing a project with chosen people or groups;
- export of audit events to other systems.

Running the server for several people keeps working as before and is experimental.

## Consequences

- A second workspace needs more than a new row: the older functions on collections, documents, traces and jobs take no workspace and must be scoped first. Until then the store offers no way to create one.
- Sharing a project needs its own decision about who may read it. Until then `created_by`, roles and the read groups of each collection are what access can be based on.
