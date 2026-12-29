# 0034. The model proposes an action, fixed rules decide

Status: accepted (built 2026-12-23; the tool loop in `lumen-server` calls it, and nothing starts that loop yet)

## Context

A model that can open pages, write files or use connected tools reads text that other people wrote. Such text can carry hidden instructions, and no filter finds all of them. So the decision whether an action may run cannot depend on the model behaving well, on what it says about the action, or on how a tool describes itself.

## Decision

The crate `lumen-actions` decides. It is pure logic: no network, files, database or clock. The caller passes the time in.

1. **Four classes.** An action gets the strictest class that applies to it.

   | Class | Example | Default | A yes can cover |
   | --- | --- | --- | --- |
   | `ReadInside` | read a project file | no question | |
   | `ReadOutside` | web page, file outside the project, connected tool that only reads | ask | this action, this place for the task, this place for the project |
   | `Undoable` | write or move a project file | preview, then ask | this action, changes by this tool for the task |
   | `Irreversible` | send, publish, delete for ever, pay, run a command | always ask | this action, once |

2. **The class comes from three sources, joined.** They are the class Lumen gives the tool, the claim of the tool's maker, and the target. A tool without a class from Lumen is `Irreversible`, whatever its maker claims. Joining never gives a looser class. An action that both changes something and reaches outside the project is `Irreversible`, so a write tool pointed at a web address is asked every time.
3. **The place is derived, not stated.** The site of a web page is its parsed origin, so `https://a.example@b.example/` belongs to `b.example`. A project path with `..`, an absolute path, a backslash or a colon is refused. So is one with a Windows device name such as `NUL` or `COM1.txt` in any part, on every system, because Windows can open a device outside the project for it. A part that looks like a Windows short name, such as `GIT~1`, is refused too, because it is a second name for another file.
4. **A yes for one action is bound to all of it.** It holds the task, the class and a BLAKE3 hash of the kind of target and of tool, target and content, each with its length in front. It is removed when used and ends five minutes after it was given.
5. **Longer permissions** hold the tool and the task or project, and for reads the place. They can have an end. A permission whose start lies in the future, because the clock was set back, does not count.
6. **After outside text was read in a task**, a permission for the task no longer covers places outside the project. The mark cannot be taken off. Changes to project files stay covered. A place remembered for the project stays covered too, because the user chose it for longer than one task.
7. **An action with an unknown outcome is asked again.** Such an action started and was cut off, so nobody can say whether it happened. No permission for the task or project covers the same tool on the same target again in that task, also when the content differs: a model that tries again rarely writes the same text letter for letter. Only a new yes for the exact action does. A read inside the project changes nothing and stays free.
8. **Every action is written down.** The table `actions` (`0029_actions.sql`) holds who asked, the tool, the target, the class, a keyed form of the hash from rule 4, who decided, and when the action was decided, started and ended. The step to "running" is forced to disk before the tool starts. When a process ends without closing its actions, the next look at the database settles them: one that was running becomes unknown, one that had not started becomes refused. A settled action never moves again, so running it needs a new proposal and a new decision. The key of that hash is random and lies in the keychain of the computer; the database holds only its name. A plain hash would let anyone with the file test a guess at a short or well-known content. Without a keychain no hash is stored, and actions and approvals work as before.
9. **A question is open for one hour.** After that, or if the clock was set to before the question was asked, a yes is refused and the action does not run. A no is always taken.
10. **A change of a project file is asked every time.** The question shows the whole old and new text. A yes for the whole task is not offered. The rules for paths are the same as for reading, and hidden and binary files, files that may not be written and missing folders are refused.
11. **What is written is what was approved.** The action holds the hash of the old file and the exact new text. Before the change, the old file is copied to a folder of Lumen that only the user of the computer and the system can open, and the copy is checked. The new text goes to a second file next to the old one. That file has the access rules of the old one before any text is in it: the mode on Linux and macOS, the access list on Windows. It is forced to disk and read again, and then takes the place of the old one in one step. If the access rules cannot be carried over, nothing is written. A volume that keeps no access rules, such as a FAT or exFAT stick, has nothing to carry over, and the change goes on; no test covers such a volume. If Lumen's own folder lies on such a volume, the folder of copies cannot be made private either. Path and old content are checked first and again right before that step. If the file is no longer the one that was shown, nothing is written.
12. **An undo never overwrites unseen work.** Only the person who asked for the change can undo it, also after a restart. If the file is no longer what the change left, the undo shows its present content and does nothing until the person confirms exactly that content. An undo is an action with its own record and its own saved copy, so it can be undone too. The saved copy of a change that failed is removed at once. When a project is deleted, the saved copies of its changes are removed and an undo is refused. What could not be removed is tried again at the next start.
13. **Types carry the rules.** Only a question can produce an approval, and a question about an `Irreversible` action has no method for a longer one. Approvals cannot be copied. A permit contains the action that was checked, so that is the one to run. Every decision has a typed reason.

## Alternatives

- **Let the model judge the risk.** The model is the part that can be fooled.
- **Trust the hints of a connected tool.** They are written by the maker of the tool. They can raise the class, but not lower it.
- **Compare the parts of an action without a hash.** Also exact, but every pending yes would keep a copy of the content.
- **End remembered places as well once outside text was read.** Stricter, but every remembered place would work for one page per task.
- **Keep the content in the record.** A user could read later what an action contained, but a copy of a mail or a file would outlive its original. The keyed hash still shows, on the computer that has the key, whether a given content is the one that was decided.

## Consequences

The rules hold only if the caller does its part:

- it names each tool uniquely, connected service included, and gives the class itself, never from model output;
- it resolves links in the file system before it calls a path a project path;
- it calls `outside_text_was_read` before the model sees text from outside, which includes imported documents and the results of connected tools;
- it shows the target and the content from the question, and for a change a preview, before it takes a yes;
- it runs the action from the permit and nothing else;
- it calls `outcome_is_unknown` when an action was cut off, and again after a restart from the records;
- it stores the recorded form of a target, which has no login, query or fragment of an address (of an address that cannot be read as a web address with a host, nothing is stored but the name of the service and a note), and never the text a tool returned. The question still shows the target in full, without the login.

Known limits:

- A web address can carry data. A fooled model can put text into an address on a site that is remembered for the project, and that site receives it. Remembering a site means trusting it with that.
- A yes to a change does not say what the file is for. A file that another program runs, such as a build script, is shown and asked like any other.
- Between the last check of a file and the step that replaces it lies a short moment. A program that writes the file exactly then loses that text.
- Saved copies hold the old text of the files in plain form and are kept as long as the project exists. A backup of the data folder holds them too.
- A replaced file is a new file with the old name. It belongs to the user Lumen runs as, and it loses extended attributes, further access lists on Linux and macOS, further streams and encryption by Windows, and its connection to other hard links.
- Permissions live in memory and end with the process. Storing and withdrawing them needs its own decision.
