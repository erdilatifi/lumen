# 0027. Collections belong to projects, projects belong to a workspace

Status: accepted (built 2026-12-22)

## Context

A collection was the largest unit in the database. Nothing could group collections with the goal and the instructions of a piece of work, and nothing said to whom a row belongs. Conversations, saved results and other user content need such a parent, and adding one to filled tables later is harder than having it from the start.

## Decision

1. **Three levels.** A workspace holds projects, a project uses collections. New tables: `workspaces`, `projects` and `project_collections` (migration `0022_workspace.sql`).
2. **One workspace, one default project.** The migration creates the workspace `local` and the project `default`, named "My work", and links every existing collection to it with write access. A collection created without a project is linked to it as well, so nobody has to create a project first. Both can be renamed. The default project cannot be archived or deleted.
3. **Links, not ownership.** A collection can be used by several projects, with `read` or `write` access for each. Project and collection must be in the same workspace. Deleting a project hides it (`deleted_at`) and leaves its collections and their documents alone.
4. **Names.** `collections.name` stays unique in the database, because commands and routes use it. A collection made for a project gets a generated `name`, and people see `display_name`. Where `display_name` is empty, `name` is shown.
5. **Columns.** Every new table has `id` (UUID v7), `workspace_id`, `created_by`, `created_at` and `updated_at`; user content also has `deleted_at`. `created_by` holds `Caller::principal()`, which is `owner` for the local user and `key:<id>` for a key. Exceptions:
   - `workspaces` is the root and has no `workspace_id`;
   - the rows `local` and `default` have fixed ids, so that code can name them;
   - `project_collections` only links two rows and takes the workspace from its project;
   - a history that is only added to may take the workspace from its parent row. The record that adds such a table names it;
   - a message (`0023_conversations.sql`) has no `deleted_at`, because it is removed only with its conversation;
   - `output_versions` (`0025_outputs.sql`) is a history that is only added to and takes the workspace from its output. It has no `updated_at`, because a version never changes. `made_by` and `message_id` say where the text comes from, `created_by` says who added the version. Going back to an old version adds a copy of it as a new one: the copy keeps `made_by` and `message_id`, and `created_by` is the person who went back. `checked` and `llm_policy` (`0030_output_origin.sql`) say whether the text was checked (`not_checked`, `partly_checked`, `checked`) and the strictest AI rule of everything it was made from. An empty rule means that it is not known and is read as `no_llm`. A version of the user takes over the rule of the version before it, and is `not_checked` when the text is another one. An output belongs to its project and stays when its conversation is deleted;
   - an action (`0029_actions.sql`) has no `deleted_at`, because it is a record of what happened;
   - `message_traces` only links a message to a trace and takes the workspace from the message. A trace belongs to the workspace of its collection, and a trace with no collection (`collection_id` is NULL) belongs to `local`. A message links only a trace of its own workspace;
   - `source_items` (`0026_sources.sql`) is the current state of each path of a source. It is named by its source and path, has no `id`, `created_by` or dates, and takes the workspace from its source;
   - `sync_runs` (`0026_sources.sql`) has `started_at` and `ended_at` in place of `created_at` and `updated_at`, and takes the workspace and `created_by` from its source;
   - `search_entries` and `search_words` (`0031_search_index.sql`) are derived from conversations, messages and outputs and can be made again from them, so they have no `created_by` and no dates. `search_entries` gives every conversation and output a number and says whether its words are out of date; triggers keep it right, whoever writes. `search_words` holds only the words, not the text. Who may see a row, and whether it is archived or deleted, is read from the row itself at every search and is never kept in the index.
   - tool servers (`0032_tool_servers.sql`): `project_tool_servers` only links two rows. `tool_approvals` is named by its server and tool, `skill_approvals` by its workspace and skill. Both hold only the last approval, so they have no `id`, and `approved_by` and `approved_at` take the place of `created_by` and the dates. A tool server has no `deleted_at`: deleting it removes its approvals and links at once, so nothing can start it again.
6. **The workspace is an argument.** Every store function on projects, and on user content added later, takes the workspace id. A row of another workspace is answered as "not found", the same as a missing one.
7. **LLM policy.** A project has its own `llm_policy`, `local_only` by default. It covers text that comes from no collection. Each collection keeps its own policy, and a project never loosens it. A collection looser than its project is refused when it is made in the project or linked to it. When the project becomes stricter afterwards, the stricter of the two counts inside the project.

## Alternatives

- **A `project_id` column on `collections`.** Simpler, but one collection could then serve only one project.
- **Rebuild `collections` with a name that is unique per workspace.** Cleaner names, at the price of rewriting a table that others point to during an upgrade.
- **A foreign key on `collections.workspace_id`.** SQLite refuses to add a column that has both a reference and a default value. The store functions check the workspace instead.

## Consequences

- An upgrade only adds tables and columns. No existing row is changed or removed.
- The older store functions on collections take no workspace. That is safe while `local` is the only workspace, so the store has no function that creates another one. See ADR 0036.
- `projects.default_connection_id` names a connection of the same workspace. It is stored, and answers do not use it yet.
