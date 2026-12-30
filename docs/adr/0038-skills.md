# 0038. A skill is text the user approved, and it gives no rights

Status: accepted (built 2026-12-28)

## Context

Skills are folders in the open Agent Skills format: a file `SKILL.md` with a name, a description and instructions, and often scripts and further texts. People copy them from the internet. The instructions go to the model, so a skill can ask for anything, and the format has a field `allowed-tools` in which a skill names tools that should run without a question. A folder can also change after somebody has read it.

## Decision

The crate `lumen-skills` reads such folders. It runs nothing and writes nothing.

1. **A skill gives no rights.** `allowed-tools` is kept as text to show to the user. No type of the crate leads from it to a permission. The rules of ADR 0034 decide about every action, also when a skill asked for it. A script of a skill is a command and is asked for every time.
2. **An approval covers the whole folder.** The digest covers the path and the content of every file. When a file changes, is added, removed or renamed, the skill is `Changed` and the user is asked again. Only an `ApprovedSkill` gives out files for the model. Before the approval the same files can be read for showing them to the user. A `.git` directly in the skill folder is left out: it is neither part of the digest nor of the files, and the screen says so. A `.git` deeper down is refused. A script is only run when it is one of the files of the skill.
3. **A file is checked again when it is read.** Its content must still be what was approved. Only files found while reading the folder can be asked for, so a path such as `../secret.txt` leads nowhere.
4. **Links are refused**, the folder itself included. They could lead out of the folder and change without the folder changing.
5. **What the user cannot see is refused:** characters that hide or reorder text, characters that show nothing (blank letters, line and paragraph separators, variation selectors; one U+FE0F stays for emoji) and control characters, in names, in the description part, in the instructions and in every text given to the model.
6. **The format is read strictly.** The name has only `a-z`, `0-9` and single hyphens and is the name of the folder. Fields that the format does not know are ignored. A refused skill is shown with the reason and does not hide the others.
7. **Everything has a limit:** 200 skills in a folder; 500 files and folders, 6 levels and 20 MB for one skill; 256 KB for one text.
8. **The description is text from outside.** It stands in the description of the tool `read_skill`, so the model reads it before anybody calls that tool. A task that is offered an approved skill therefore counts from its start as a task that read text from outside: "allow for this task" no longer covers a target outside the project.

## Alternatives

- *Follow `allowed-tools`.* Whoever writes a skill would then decide what runs without a question.
- *Approve only `SKILL.md`.* A script or a further text could change without anybody noticing.
- *Repair files that break the format, as some programs do.* The user would then approve something other than what the file says.

## Consequences

- The digest shows that a skill is the one that was approved. It does not show that it is harmless. Ordinary words can still mislead a model, and the user should read a skill before approving it.
- Before a script runs, the part that runs it must read the skill again and compare the digest. Between that check and the start, another program of the same user could still change the file.
- A skill that is linked into the folder has to be copied there.
- The server keeps the approved digest of each skill, at most 20, and only the owner or an admin key in group `*` can give or take an approval, and giving one needs a key or the start secret. The model sees the names and descriptions of approved skills and reads them with the tool `read_skill`. What it reads counts as text from outside.
- Not built yet: the screen, and running scripts, which waits for the tool that runs a command.
