# Privacy

Lumen runs on your computer. It needs no account, and it has no usage statistics or crash reporting of its own.

## What it keeps

Everything is in the data directory: your documents' text, the search indexes, your conversations and the records of answers. [Running and scaling](operations.md#one-process) lists the files. Models are in the models folder.

What Lumen notes about single sentences of an answer, your marks on them included, and the stored checks of the `/verify` endpoint and the proxy are deleted after 90 days (`learning.retention_days`; `0` keeps them). A sentence that was reviewed by hand or is part of a test set is kept, and so are your marks on every sentence of that answer. What you say about a whole answer stays with that answer's record, also after its conversation is deleted.

With `learning.catch_up` on, Lumen asks Windows how long ago the last keyboard or mouse input was, never which key or window, and stores nothing of it.

## When something leaves your computer

| When | What is sent | Where to |
| --- | --- | --- |
| A model is downloaded | a request for the model's files | huggingface.co |
| A project is set to `remote_allowed`, or a collection you ask outside a project is, and a hosted model is connected | your question, the passages found for it in collections that are also `remote_allowed`, and, where Lumen uses them in an answer, the project's instructions and goal, earlier messages of the conversation and what it remembers about you | the provider you connected |
| You add or check a model connection | short test requests, with your key | the address you gave |
| You send requests through `lumen proxy` | what your program sends | the provider set as its upstream |
| You set up an LLM as the checker | the sentence to check and its passages | the address you gave |
| You add a web page as a source | requests for that page | the site |
| You add a git repository as a source | the requests `git` makes to fetch it | the repository's address |
| You connect a tool server | what a call to the tool needs | that server |
| A tool server asks you to sign in | sign-in requests | the server's sign-in address |
| You use Qdrant for the vectors | the vectors | the Qdrant address you gave |
| A build with an update key looks for updates | a request for the update file | the update address of the build |

A new project and a new collection are `local_only`: no hosted model reads them. See the [security model](security.md) for the other policies, and `LUMEN_NO_LLM` to keep every language model away.

Two things are outside what Lumen controls. A tool server that Lumen starts as a program on your computer is that program, and it can send what it likes. The desktop app draws its screen with the system's web view (WebView2 on Windows); we cannot rule out that this component sends its own data to its maker.

## Removing your data

Removing a folder takes its documents out of search, but their text stays in the database until you erase it with `POST /v1/collections/{id}/erase-removed` ([HTTP API](api.md)). Messages, tool results, outputs and answer records keep the passages they quoted.

Deleting a conversation hides it; it does not erase its text. Its messages, answer records and what you said about whole answers stay in the database. Erasing a project removes them (`POST /v1/projects/{id}/erase`), but the default project cannot be erased. `lumen learn forget <trace>` removes one answer's record, with what you said about it; the message in the conversation stays.

To delete everything, stop Lumen and delete the data directory and the models folder. Copies made before upgrades are in `backups/` inside the data directory. `DELETE /v1/backup/old-copies` deletes them, and the copies made before a restore; it needs an admin key of every group. Backups you made elsewhere stay where you put them.

What a project taught Lumen can be read, switched off and reset without deleting the project: `GET /v1/projects/{id}/learned`, `PUT /v1/projects/{id}/learned/enabled` and `DELETE /v1/projects/{id}/learned`. While learning is off, the project's own search order is not used, and the project never learns from what is done in that time. A reset deletes what was learned for the project, and the project never learns from earlier answers again. Both cover only this project's own learning: the collections it uses keep what they learned and still learn from its answers. Your answers and feedback stay.

To remove one project and its text, open the project on the Projects screen and choose Erase. This removes its conversations, results, facts, actions with their saved copies, answer records and the collections you choose with it, never your own folders. Backups and some log files may still hold the text, and Lumen lists what may.
