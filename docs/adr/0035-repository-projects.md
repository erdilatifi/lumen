# 0035. A repository belongs to a project, and a task runs only confirmed commands

## Context

Lumen is to work on code: make a change in its own worktree, run the tests, and show the proof. A repository holds text that anyone who wrote to it controls, including build scripts and files that name commands.

## Decision

1. A repository is a row of one project: the path of the checkout on this computer and the name of its main branch (`0034_repositories.sql`). Lumen never works in that checkout. Tasks get their own worktrees.
2. A command is a program and its arguments, kept apart, not one line for a shell.
3. Lumen may suggest commands it finds in the project. A suggestion allows nothing. A person confirms a command once for a repository, and only exactly those words in that folder count as confirmed. A task can run no other command. It still asks before it runs a confirmed one: a yes for once also covers the same command again while the files are exactly as that run left them, and a yes for the task covers that command until the task ends, also after the files change. Adding a repository and confirming a command give Lumen a new power, so the caller has to show who it is.
4. The store refuses a command, path or branch with a character that is not visible, or with any space other than the plain one, so what the person reads is what runs.
5. Removing a repository removes its confirmations. A deleted project loses its repositories and their confirmations; an archived one takes no new repository and no new confirmation.
6. A task's worktree lives in Lumen's own folder, on a copy of the objects the task needs, so the checkout of the person is only read. Lumen removes a worktree only when nothing in it would be lost: no changed, untracked, ignored or hidden file and no commit the person does not have. Otherwise it stays and Lumen names what holds it. A marker records a creation or a removal in progress, so either one is finished after a crash, and a folder that does not belong to that copy is left alone. A person sees every copy with its size and may remove one with the work in it, after Lumen has named that work. Erasing a project removes its copies.

## Consequences

A confirmation covers the words, not what they start: `npm run test` runs whatever the script says at that time. That is why tasks run with limits and without Lumen's keys. A confirmed command runs with the rights of the person and can read what the person can read; full isolation is not part of the first release. Lumen does not hand it its keys: it starts with a clean environment and a home folder of its own. Only on Linux is it also tested that the command cannot read the environment of Lumen itself.
