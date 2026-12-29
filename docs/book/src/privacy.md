# Privacy

Lumen runs on your computer. It needs no account, and it has no usage statistics or crash reporting of its own.

## What it keeps

Everything is in the data directory: your documents' text, the search indexes, your conversations and the records of answers. [Running and scaling](operations.md#one-process) lists the files. Models are in the models folder.

Rows about single answers, your feedback on them and the stored checks of the `/verify` endpoint and the proxy are deleted after 90 days (`learning.retention_days`; `0` keeps them).

## When something leaves your computer

| When | What is sent | Where to |
| --- | --- | --- |
| A model is downloaded | a request for the model's files | huggingface.co |
| A collection is set to `remote_allowed` and a hosted model is connected | your question and the passages found for it | the provider you connected |
| You set up an LLM as the checker | the sentence to check and its passages | the address you gave |
| You add a web page as a source | requests for that page | the site |
| You connect a tool server | what a call to the tool needs | that server |
| You use Qdrant for the vectors | the vectors | the Qdrant address you gave |
| A build with an update key looks for updates | a request for the update file | the update address of the build |

A new collection is `local_only`: no hosted model reads it. See the [security model](security.md) for the other policies, and `LUMEN_NO_LLM` to keep every language model away.

## Removing your data

Removing a folder takes its documents out of search, but their text stays in the database. To delete everything, stop Lumen and delete the data directory and the models folder. Copies made before upgrades are in `backups/` inside the data directory. Backups you made elsewhere stay where you put them.
