# 0039. A person starts an agent task

Status: accepted (being built; tasks cannot be started yet)

## Context

The tool loop can act (ADR 0034). A person needs a way to start it from a conversation, to see what it does and to stop it, on their own computer and within limits.

## Decision

1. **A task belongs to a conversation.** It is stored with its project, conversation, question, answer, model, folder and limits. They are fixed at the start. If the folder, the project's policy, the connection or the person's right changes while it runs, the next step stops and says why.
2. **A project has at most one folder for tasks.** An admin of everything sets it, with a proven caller. It is the only place a task's file tools reach. A folder of Lumen itself is refused. Without a folder a task has no file tools.
3. **The folder is not a repository.** A repository (ADR 0035) is a git checkout in which approved commands run in separate worktrees, and a project may have several. The folder is one place, which need not be under git, and no command runs in it. When both name the same path, file tools change files of the checkout itself, after a yes for each change, and repository worktrees are not touched.
   An admin may choose one repository when the task starts. The task then gets a worktree of its own (ADR 0035) before its first step, with tools to find, read and change code in it and to run confirmed commands there. The person sees the repository and the tools before the start, and the task stops if the repository or the right to use it goes away.
   A command counts as passed only when it ended with exit code 0, and only for exactly the files it ran on. Text from outside that the task reads does not cancel a yes for a command, because the task cannot change the words of a confirmed command.
4. **Deleting stops.** Deleting a conversation asks its running task to stop before the conversation is hidden. Deleting a project removes its tasks and its folder. A task that finds its record gone or asked to stop writes nothing more.
