# Changelog

## [0.2.0](https://github.com/erdilatifi/lumen/compare/v0.1.2...v0.2.0) (2026-12-30)


### Features

* add HTTP routes for saved results ([d77a2b6](https://github.com/erdilatifi/lumen/commit/d77a2b6656df5addb93b10aa47cb13595f0ac756))
* **agent:** write project files with a preview, a saved copy and undo ([4c0dd41](https://github.com/erdilatifi/lumen/commit/4c0dd415fd8ceb25fc432c14289e0412654665f1))
* answers use memory when asked ([15cd84e](https://github.com/erdilatifi/lumen/commit/15cd84e3a16bd87d000d6a088ef499c5a7c1f6dd))
* **api:** list, answer and undo the actions of the agent ([ebb88ce](https://github.com/erdilatifi/lumen/commit/ebb88ce293005d18913c9f0f2a0e57801276a07f))
* ask with a ChatGPT plan and keep the sign-in, switched off ([c28c760](https://github.com/erdilatifi/lumen/commit/c28c760b5275bfc40cdfb9367a3308780bf31fe4))
* change model connections while Lumen runs ([4b56389](https://github.com/erdilatifi/lumen/commit/4b56389ccfbff7e3188b16f204e79d472a756de0))
* choose a folder in the desktop app and count what is passed over ([2adced2](https://github.com/erdilatifi/lumen/commit/2adced28a9e07781aa7de23bf95c976661261b83))
* connect to MCP servers of others and call only approved tools ([87afb92](https://github.com/erdilatifi/lumen/commit/87afb92e4ab72a4c83e7b551eb6dd12623b64ecc))
* connect to OpenAI with an API key ([bc73d6d](https://github.com/erdilatifi/lumen/commit/bc73d6d40898387cd55326a618284bfccc5c4500))
* connect to OpenAI with an API key ([3d24c3f](https://github.com/erdilatifi/lumen/commit/3d24c3f5f1b221669032d24a4b632b1305ddde11))
* delete the stored text of removed documents on request ([97ea15b](https://github.com/erdilatifi/lumen/commit/97ea15be313d2296fd0e541477c64b7238e08cf9))
* delete the stored text of removed documents on request ([a3dce43](https://github.com/erdilatifi/lumen/commit/a3dce4382e9d207dc204fda146f2cb164eb2de46))
* erase a project and the text it holds ([11330f9](https://github.com/erdilatifi/lumen/commit/11330f9cd13cac2e66a0fb229da363a54401e18f))
* export and import a project over the API ([ad0d56d](https://github.com/erdilatifi/lumen/commit/ad0d56da1e3da47840dee761f9f83b81efed18e2))
* fifth train, learning controls per project and a clearer privacy page ([efc0b16](https://github.com/erdilatifi/lumen/commit/efc0b16df905a05e50706c44760e1b992d76dc47))
* hold an imported project's instructions until they are accepted ([d980303](https://github.com/erdilatifi/lumen/commit/d980303b71e05a37527a6268872ef0608b2c0a98))
* keep imported messages apart from what the person and Lumen said ([cd859be](https://github.com/erdilatifi/lumen/commit/cd859be394ffb6418f3e5e50811a529407e54b5f))
* keep what a person did as learning signals of its project ([a45b1b2](https://github.com/erdilatifi/lumen/commit/a45b1b2d65807d587de28cf3f2a39ca07ab5736e))
* learn a search order for a project, promote it after its test, and undo it ([a7d881d](https://github.com/erdilatifi/lumen/commit/a7d881ddb7bc7d129a02788996f7af93660ad7f7))
* **learning:** count each project's learning signals in the nightly run ([950bdc1](https://github.com/erdilatifi/lumen/commit/950bdc1e3d04c6a126b573c85d01ddee14fbcd8e))
* **learning:** stop automatic runs when the computer is needed and catch up a missed night ([6da3706](https://github.com/erdilatifi/lumen/commit/6da3706f5085aed01b97ffdade2b9858d22cd890))
* **learning:** take back a project's search order when results get worse and say so ([3b63814](https://github.com/erdilatifi/lumen/commit/3b63814dd7d0aa1ff431cbff9b40b25a15249087))
* list the programs that still wait for permission ([a67721c](https://github.com/erdilatifi/lumen/commit/a67721caf0166d70bcb306830c81c0807d4f4203))
* list the programs that still wait for permission ([2ef0193](https://github.com/erdilatifi/lumen/commit/2ef0193a4ebef8076fcf94b0827efde47fefb93e))
* **mcp:** sign in to connected servers through the browser ([2f93573](https://github.com/erdilatifi/lumen/commit/2f935737b07b093997012bd23f63e38a1bb1dfb6))
* read approved skill folders as instructions ([07407d8](https://github.com/erdilatifi/lumen/commit/07407d8e68ecccc11ee38b6b70d8548644f7c4df))
* remember and forget by words in a chat ([a023c38](https://github.com/erdilatifi/lumen/commit/a023c38436abdbae2a3656139473586b01ec8b7f))
* remember and forget by words in a chat ([5e32cdc](https://github.com/erdilatifi/lumen/commit/5e32cdca92097ff2677da09adb98a1e7687c7e15))
* **results:** save an answer as a result and export it with its state and sources ([b724950](https://github.com/erdilatifi/lumen/commit/b724950551d8b7dc1463e82f7dd484408fe0df8a))
* say how many answers used a forgotten fact ([87c846a](https://github.com/erdilatifi/lumen/commit/87c846af47c096f803e87cad1a111fd9aa63ea11))
* say in chat what came from a project file and save no memory from it ([06265da](https://github.com/erdilatifi/lumen/commit/06265da26aa4efaa9324bc35c00d1c8003c5ced1))
* **server:** check an agent task's answer against what its tools read ([89f5776](https://github.com/erdilatifi/lumen/commit/89f5776d8ea6ee36abe52b6afbeb942ca1480195))
* **server:** find text in a task's files within bounds ([9f25e1c](https://github.com/erdilatifi/lumen/commit/9f25e1c547ee6648f7bf3090d212b0c2283ba260))
* **server:** give a project one folder and keep tables for agent tasks ([45a0f6c](https://github.com/erdilatifi/lumen/commit/45a0f6c29dec516ca40573048ea2e2a9df6fc17f))
* **server:** name files that disagree among the organise suggestions ([d06e1c6](https://github.com/erdilatifi/lumen/commit/d06e1c6b4c3813e241eb1e39545adaccd9c9bbb9))
* **server:** read approved skill folders as instructions ([f28c39d](https://github.com/erdilatifi/lumen/commit/f28c39d48b254bd4c2d3f4e14d48fd9b5e320fe3))
* **server:** read, switch off and reset what a project learned ([10eaa6d](https://github.com/erdilatifi/lumen/commit/10eaa6df47f4e22090b8467efc23c7984a2418ff))
* **server:** run scheduled tasks on a local model and keep the result as a draft ([51bab44](https://github.com/erdilatifi/lumen/commit/51bab447f6ffea5a67e98cbb03fbb74f1c3d7865))
* **server:** start, watch and stop agent tasks ([e126698](https://github.com/erdilatifi/lumen/commit/e126698eb1c55c5f40fa05f05f02950f12351f8e))
* show, answer and undo the agent's actions on Activity ([d6d69a9](https://github.com/erdilatifi/lumen/commit/d6d69a9596eed3514fd0c5f89ca1ba262c8ea275))
* sign in with ChatGPT, switched off ([2f82ceb](https://github.com/erdilatifi/lumen/commit/2f82ceb0b49e97ade14c53129270ea5225dd0ef8))
* starters, usage, memory in answers, plain errors and help, checked together ([d7e87f8](https://github.com/erdilatifi/lumen/commit/d7e87f811688d16dbbc5c68933ed2439f6a82042))
* **store:** a version of an output says whether it was checked and which AI rule it carries ([7cb0da6](https://github.com/erdilatifi/lumen/commit/7cb0da6499fbe7e491a1c1f6467fbeddac2845a7))
* **store:** add a stored search index ([b1c455a](https://github.com/erdilatifi/lumen/commit/b1c455a0be2e2ced2a50d671920c8ecdf947b9a3))
* **store:** keep scheduled tasks, switched off until enabled ([63cddab](https://github.com/erdilatifi/lumen/commit/63cddab86ca3c33474b1b9b29abb9870e6cab2e4))
* **store:** keep tool servers, their projects and what was approved ([81632cf](https://github.com/erdilatifi/lumen/commit/81632cfc1e429f2697a1c48daf778c6e18d2a2db))
* **store:** limit a scheduled task by minutes and steps ([957c31d](https://github.com/erdilatifi/lumen/commit/957c31d9a62f589eb0de693ea80eb7fc1475036e))
* **store:** record every action from question to end ([cacf5fa](https://github.com/erdilatifi/lumen/commit/cacf5fabacd586895ba580127ffc30fdab9fa86e))
* **store:** start, stop and end agent tasks ([386dd48](https://github.com/erdilatifi/lumen/commit/386dd484aab57aa99f9b855202a5d20754ec700c))
* **store:** take a removed file's quotes out of stored messages ([d33719f](https://github.com/erdilatifi/lumen/commit/d33719f65b87d729e13d1e658635f079c1a760f3))
* **store:** write a project to a file and read it back ([37186da](https://github.com/erdilatifi/lumen/commit/37186daa1ee71fcf4315c73dc437b1947b35c5e9))
* suggest topics and near-copies for a collection, off by default ([d505f23](https://github.com/erdilatifi/lumen/commit/d505f2303a527f1a0969c03d030289b84e93d988))
* suggest topics and near-copies for a collection, off by default ([5d79b5c](https://github.com/erdilatifi/lumen/commit/5d79b5c38b55384775df103dd6fdfeb6177845b9))
* **web:** accept held imported text only after it is read, or delete it ([8a511fe](https://github.com/erdilatifi/lumen/commit/8a511fe5cfd1c95b7b19b310c45c85f84b50b3ff))
* **web:** answer common questions on the help screen and link to them ([16710fd](https://github.com/erdilatifi/lumen/commit/16710fdac5adee75c675202eed238b811590731d))
* **web:** close a source with Escape and test the main journey with keys alone ([ba3a348](https://github.com/erdilatifi/lumen/commit/ba3a34884f89f86816bffe812d17181cd64066e3))
* **web:** keyboard focus, screen titles, mark names and text that follows the reader's size ([2584643](https://github.com/erdilatifi/lumen/commit/258464377fe0773e00ea711dfef65c44fa01d79b))
* **web:** read and approve skills on their own screen ([68f3303](https://github.com/erdilatifi/lumen/commit/68f3303a8acdb16c3a143efa1ae9ea0463507ed8))
* **web:** read held imported text before accepting it ([27f1e16](https://github.com/erdilatifi/lumen/commit/27f1e1637949e7d777da899ae1a4a6b8d870a8f5))
* **web:** read, edit, compare and export saved results ([a5c033d](https://github.com/erdilatifi/lumen/commit/a5c033d4d1b3035345a6084b15f2e8f145cbfb80))
* **web:** save, export, print and tick saved results on the results screen ([135d148](https://github.com/erdilatifi/lumen/commit/135d1480ed544c2309ea2f5bf7f0ed70beff4bfa))
* **web:** say errors in plain words ([f878103](https://github.com/erdilatifi/lumen/commit/f878103f6d99cd64080eb0899077c643370113d3))
* **web:** show actions, their exact content and the question on Activity ([8f93f3d](https://github.com/erdilatifi/lumen/commit/8f93f3dacb988c80f7a63198ceb60f475328d45c))
* **web:** start, follow and stop an agent task from a chat ([9f418a4](https://github.com/erdilatifi/lumen/commit/9f418a431df0caecc17b9ab53b099c67b32f15a4))
* **web:** use plain words in the details panel ([567b572](https://github.com/erdilatifi/lumen/commit/567b572dcf6773b99af932679294cf8dd3d1f59a))


### Bug Fixes

* accept imported instructions only from a caller who shows who it is ([c5c6792](https://github.com/erdilatifi/lumen/commit/c5c67920d3341b4dc2769d277c72f71565561391))
* **agent:** do not read back an answer that names unsearched collections ([1d46569](https://github.com/erdilatifi/lumen/commit/1d46569e00f538598b362085e066996cd5f6a9a4))
* **agent:** do not read back an answer that names unsearched collections ([9efd390](https://github.com/erdilatifi/lumen/commit/9efd390e34c07d48cb6d5a7d8fd5a2a844c6d30f))
* **agent:** keep imported goal and instructions from the agent until they are accepted ([b338b94](https://github.com/erdilatifi/lumen/commit/b338b94c841ac847cc6ba5dabf7b5a5f0d2796d9))
* **api:** describe the skill file path as a query value ([e3af0c1](https://github.com/erdilatifi/lumen/commit/e3af0c1182e09638d230ab3811d380be9e3d5bc3))
* bound the memory an answer is given ([b1e87b6](https://github.com/erdilatifi/lumen/commit/b1e87b62a51f837a61f5fe5707cefa8854ad54d4))
* **cli:** count the catch-up setting ([b89a206](https://github.com/erdilatifi/lumen/commit/b89a20679e0fab54dd2bac7649cc5f579a5bdc42))
* **cli:** count the setting that both sides added ([31b5916](https://github.com/erdilatifi/lumen/commit/31b591690f8d45a0a333607e3e805234c2f5440c))
* close five gaps in erasing a project ([5f4a891](https://github.com/erdilatifi/lumen/commit/5f4a891a35481959ecfc5599ac4103115450c95d))
* **core:** keep the paragraph helper apart from the text code the checker uses ([025e2fd](https://github.com/erdilatifi/lumen/commit/025e2fd080932ac642896d9a9c1d97280794ce1c))
* count only what a person is known to have done and index the deletion triggers ([d71b560](https://github.com/erdilatifi/lumen/commit/d71b560afb32139d267318c30da5880af835af10))
* delete the source signals of a removed document ([56d0da8](https://github.com/erdilatifi/lumen/commit/56d0da8db31a46a77fca3bda3aad881b9734dfdc))
* **desktop:** do not take the log of the run before for the started program ([6e7a893](https://github.com/erdilatifi/lumen/commit/6e7a893ae569c45c90336e58698e0c10bd72f1b7))
* **desktop:** keep a page of a stopped server out of the browser ([395a3c2](https://github.com/erdilatifi/lumen/commit/395a3c21caa433384c9d9ba3af82bed9c50b2118))
* **desktop:** write each line of the log in one piece ([967f2c7](https://github.com/erdilatifi/lumen/commit/967f2c766299ebefab6694953f93cef1773b4610))
* **desktop:** write the update step again when another program reads it ([dce7542](https://github.com/erdilatifi/lumen/commit/dce754267523b4410f6558cacc759e5f5bfcc5f2))
* do not read an answer again once a fact it used is gone ([9a74cdc](https://github.com/erdilatifi/lumen/commit/9a74cdcf040d3a77b0e3cd20ed0629834dae9e49))
* forget only the exact fact and wipe it only from its owner's chats ([8699c21](https://github.com/erdilatifi/lumen/commit/8699c2102cb04c3badfe0401d813bf18b9186028))
* **ingest:** pass the folder root without a second borrow ([c75dae7](https://github.com/erdilatifi/lumen/commit/c75dae78b6e207224d819e1b881855a4fb245ec4))
* keep a signed-out ChatGPT sign-in signed out ([2323e70](https://github.com/erdilatifi/lumen/commit/2323e70c1208eec38813d6c1f6638b05e3ce7321))
* keep an answer that used a private fact on this computer ([e179c88](https://github.com/erdilatifi/lumen/commit/e179c88c37cc62cfc4691b45b4404a57ff021599))
* keep instructions and facts about the question from pushing each other out ([99d2867](https://github.com/erdilatifi/lumen/commit/99d28677d8021a8484db98148ce1167dae6d0d28))
* keep no trace of an answer that ends after its project was erased ([bd2cdbd](https://github.com/erdilatifi/lumen/commit/bd2cdbde5ab806877858a9fea05f7ea44d724a45))
* keep open questions listed and show exactly what is not plain text ([74a4513](https://github.com/erdilatifi/lumen/commit/74a4513bb8fddb9b9a70f420381b442881ce85be))
* know a full disk on any Windows language and never call it damage ([0582fb8](https://github.com/erdilatifi/lumen/commit/0582fb861fa69a384505f32d18a55c4876538260))
* **learning:** bring the machine trait into scope ([973ab30](https://github.com/erdilatifi/lumen/commit/973ab30f5155f16519e29256e78ab0d58b52bafa))
* **learning:** hold back a trial after an alarm and say what the alarm can miss ([bdefe60](https://github.com/erdilatifi/lumen/commit/bdefe60312f7a019e5c0c4663b678dc0ef5f05f6))
* **learning:** leave polled reads out of use and retry a stopped night ([b8ba9ff](https://github.com/erdilatifi/lumen/commit/b8ba9ff076eff53ca818cded619a762662172b96))
* **learning:** nothing learned before a switch or a reset is written after it ([e58bac0](https://github.com/erdilatifi/lumen/commit/e58bac006073d85c939bc0cbb5a90083d1f2bddb))
* **llm:** ask again without stream options after a 422 too ([c9a2ef1](https://github.com/erdilatifi/lumen/commit/c9a2ef140519dcddc65458fd072505b631bd1224))
* **llm:** keep the reasoning effort per model and leave OpenAI off until it is named ([2827f08](https://github.com/erdilatifi/lumen/commit/2827f08c454586843a5afb5e8c9490c0a846327c))
* **llm:** send OpenAI-only fields only to OpenAI's own address ([667e7ae](https://github.com/erdilatifi/lumen/commit/667e7aeb4eefd19ea39b76e6317fd7096f897f58))
* make the learning signal tests compile ([388c351](https://github.com/erdilatifi/lumen/commit/388c3511cd811c806e99540e459131ee121afd67))
* **memory:** check the whole paragraph without remembered verdicts before level 3 ([44851f2](https://github.com/erdilatifi/lumen/commit/44851f21bf1313304f1fd9d6a7f87b8058dcd6e5))
* **memory:** refuse to verify a fact its paragraph contradicts ([f274729](https://github.com/erdilatifi/lumen/commit/f2747293bd8786693996d78f59d401389ba15881))
* name the kind of every remembered line so a fact cannot pose as an instruction ([038d5b9](https://github.com/erdilatifi/lumen/commit/038d5b9736afe92afae44008c9ebe3dbec7bd3e7))
* need a proven caller for a yes, an undo and a new key ([97df337](https://github.com/erdilatifi/lumen/commit/97df337ea2464e690104ac44a04c11f3b230b4fd))
* need a proven caller to approve a skill ([8393c22](https://github.com/erdilatifi/lumen/commit/8393c228b0a437bf2bbd9bc2b5cf43fb13f5a09f))
* price cache writes at the highest rate ([d118e85](https://github.com/erdilatifi/lumen/commit/d118e85dd8af97e9e27db96db8ef20fec68f69af))
* **results:** a list marker in front of a sentence keeps its link to the answer ([71d93d6](https://github.com/erdilatifi/lumen/commit/71d93d6ac4932b621d5e3d61e1b530ae305b38b8))
* **results:** a tab counts as two spaces in the Word export ([c9cafcf](https://github.com/erdilatifi/lumen/commit/c9cafcfde2fdf23e7409158e89f29376b6401792))
* run the base program of verify-speed with its own settings ([1e6611d](https://github.com/erdilatifi/lumen/commit/1e6611d2c4d42db88a517bfe4de6ac143ffa2cc3))
* say plainly when the disk is full ([25f0cf9](https://github.com/erdilatifi/lumen/commit/25f0cf94884a184c2b177f9231e83a031b0a03f0))
* say plainly when the disk is full ([2442cd7](https://github.com/erdilatifi/lumen/commit/2442cd75598dc746e81b1df82a4bcb8593d71fb0))
* serialize the ChatGPT token refresh, keep the sign-in through a keychain failure and reuse the callback page ([9f8d988](https://github.com/erdilatifi/lumen/commit/9f8d988b0df4890946fc6d05f3595afca48b3eda))
* **server:** a source read or a move never backs what the task changed ([fa07033](https://github.com/erdilatifi/lumen/commit/fa07033540841104d5cd0980d066169ba0290b70))
* **server:** a task never backs its answer with its own words, and checking can be stopped ([a9a67f8](https://github.com/erdilatifi/lumen/commit/a9a67f8b9662dbd15857f28e0f269a8b2ddb111c))
* **server:** adding a repository or confirming a command needs a proven caller ([3d13715](https://github.com/erdilatifi/lumen/commit/3d13715ba088a92aea26bf40d9915cb6a6366731))
* **server:** ask again for a skill whose folder went away ([dc19068](https://github.com/erdilatifi/lumen/commit/dc190689a96370e15ff1a8ebbce825224127c345))
* **server:** bound a file search in time and say what it did not search ([caf0e55](https://github.com/erdilatifi/lumen/commit/caf0e5519271e5b7affa4e24a7728bc91efbcce2))
* **server:** close every agent task, read its actions live and say who gets the text ([7413758](https://github.com/erdilatifi/lumen/commit/7413758d5878fd4235b237b49cf3890c88fc2f88))
* **server:** compare every differing near-copy with other files and score each pair once ([dfc0227](https://github.com/erdilatifi/lumen/commit/dfc0227f6070569251ed0ca32c9a1664f3b95c48))
* **server:** compare past copies, check both ways and say when the look was partial ([51750e5](https://github.com/erdilatifi/lumen/commit/51750e59bf17f6ccf8473391c9a3e91622581b29))
* **server:** guard what a scheduled task may save and go on after a failed one ([ff7e07c](https://github.com/erdilatifi/lumen/commit/ff7e07cdfc54527c5176eb17f3fb6ae9da25f0ad))
* **server:** import the error body the new route names ([0584d0a](https://github.com/erdilatifi/lumen/commit/0584d0ad1ffcd575fcb919ca034902e1c2cd2bd5))
* **server:** keep a sign-in whole when it cannot be read and refuse a key that looks like its list ([4a85b85](https://github.com/erdilatifi/lumen/commit/4a85b8512e667863009c572492871e0d553227ac))
* **server:** keep an import's answer when its indexing cannot start ([38ad743](https://github.com/erdilatifi/lumen/commit/38ad743ecec742424704fd52921c13065223b6dd))
* **server:** keep an import's documents and dates, one indexing job per collection ([f7e5a4b](https://github.com/erdilatifi/lumen/commit/f7e5a4b607899ad018427bb9bd0a33fabc754743))
* **server:** keep skill approvals in their table and mark an offered skill as outside text ([8b2e412](https://github.com/erdilatifi/lumen/commit/8b2e4127fa9a0325472f56dd678d641c89e7b7c6))
* **server:** keep task worktrees safe after a crash and across processes ([70c8475](https://github.com/erdilatifi/lumen/commit/70c84750b6666335e43dba17702fc696199f478a))
* **server:** keep the chunk whole when grouping it by document ([38d902f](https://github.com/erdilatifi/lumen/commit/38d902f56aee01823ab364350359acdb59489a32))
* **server:** leave other tasks' worktree entries and live git locks alone ([64f2cfb](https://github.com/erdilatifi/lumen/commit/64f2cfb5c11d5dee40f19b587e9e00f0368f832e))
* **server:** mark an answer that was not checked as unchecked ([b537c16](https://github.com/erdilatifi/lumen/commit/b537c168443249d0b33b1cdb552054a367ef776f))
* **server:** name a configured provider's host, show undone changes, correct the start tests ([bde8643](https://github.com/erdilatifi/lumen/commit/bde8643370cc06617a3ba96e80d1e9ae3cef733d))
* **server:** name the role a schedule's key starts from ([b93b2a8](https://github.com/erdilatifi/lumen/commit/b93b2a8594f83db600fe96c6f1330cf166b582f4))
* **server:** pass on that a tool's description is outside text while a task runs it ([0c6222e](https://github.com/erdilatifi/lumen/commit/0c6222ecb5ba0c1c32ceb161429c06126cbe1370))
* **server:** remove nested and listed citation marks from remembered words and earlier turns ([6f89ab7](https://github.com/erdilatifi/lumen/commit/6f89ab71ff3c7012c73222ed4a5848df6472e31c))
* **server:** say both reasons an erase can stay unfinished ([fecee23](https://github.com/erdilatifi/lumen/commit/fecee23b7100f32ca08e3d28db0067768c67fbfb))
* **server:** start a history with no remembered facts ([1e6a1cc](https://github.com/erdilatifi/lumen/commit/1e6a1ccb1d91126021862475297340a82162ea6a))
* **server:** treat project instructions as outside text in an agent task ([c0d41c3](https://github.com/erdilatifi/lumen/commit/c0d41c30ee2b0961b37f813b14ce5288687d46e5))
* **server:** wait for the tools before a scheduled run ([6afa323](https://github.com/erdilatifi/lumen/commit/6afa323cf839e92c1cc16bfe6712e1b66db094ea))
* **server:** what shows as undone follows the finished undos, and an undo is always settled ([bfd3ce1](https://github.com/erdilatifi/lumen/commit/bfd3ce10ab849ca2d8d01a48a090dc70385a7275))
* **sources:** count every secret once and walk the folder twice in an estimate ([d74307b](https://github.com/erdilatifi/lumen/commit/d74307be5a22aad230480d49c5d1b6c88d2ce968))
* **store:** build the removed-text erase ([2b19018](https://github.com/erdilatifi/lumen/commit/2b190184617efcd999b39b7ba83035d6c36d8255))
* **store:** clear forgotten words from the search index ([ceef73c](https://github.com/erdilatifi/lumen/commit/ceef73c08c8a6219728aa61ea9aabd0b76bd2b77))
* **store:** compare one action id without a needless copy ([83df4e4](https://github.com/erdilatifi/lumen/commit/83df4e4f881021f33844d5340057f4c71e181c6e))
* **store:** count the migrations that the joined branches bring ([0cec95c](https://github.com/erdilatifi/lumen/commit/0cec95c0043ed994618f3c205caf8a5bcd6257c1))
* **store:** do not apply instructions from an imported project file ([67b3511](https://github.com/erdilatifi/lumen/commit/67b3511a38b536f627ad449286a58aa9db1ec11f))
* **store:** drop an import the joined tests no longer use ([1257a18](https://github.com/erdilatifi/lumen/commit/1257a18b73a18a8bb0b4fe6d490a1f8f0c7943a2))
* **store:** forget a deleted project's repositories and take migration 0034 ([f83f3c8](https://github.com/erdilatifi/lumen/commit/f83f3c823cd64030da9590ef8fc6304292a29ea2))
* **store:** give imported versions no expected predecessor ([67873fe](https://github.com/erdilatifi/lumen/commit/67873fef2785fda20540e10dbea383181e558342))
* **store:** import the project check the action listing uses ([1962baf](https://github.com/erdilatifi/lumen/commit/1962baf1b281905b24aa7908c6488386341b5165))
* **store:** keep older-database tests and workspace scoping right with schedules ([5727983](https://github.com/erdilatifi/lumen/commit/5727983f5058a413180b813b6c03935fd9f2d69f))
* **store:** leave no erased text in search files and say what is kept ([3d32e44](https://github.com/erdilatifi/lumen/commit/3d32e44c2d2ba9ffd39748c3637bb3f09e08b09c))
* **store:** name the workspace in every statement that erases a project ([efd769f](https://github.com/erdilatifi/lumen/commit/efd769fe444379cf21fddb92f5f9457c268ce76c))
* **store:** name the workspace when a checked span is read, and undo 0035 in the upgrade tests ([1c5c2f4](https://github.com/erdilatifi/lumen/commit/1c5c2f4fa66dbe2c17daaf82e9974528359251dc))
* **store:** name the workspace when wording is wiped ([8831f6b](https://github.com/erdilatifi/lumen/commit/8831f6b81bc2634d3660fdf2cb2348d5f2ded1f2))
* **store:** pass the fact ids to the count as a value ([3a23ed2](https://github.com/erdilatifi/lumen/commit/3a23ed29c84c2fce825c0ff288525444af4c96fc))
* **store:** read the quoted text only from its own workspace ([45559c7](https://github.com/erdilatifi/lumen/commit/45559c7fc05e954181461319ba2bf0823d9052ff))
* **store:** record a promotion in one transaction with its project check ([2f65d99](https://github.com/erdilatifi/lumen/commit/2f65d99aacd24541a285dcd4dc9844f9908497c7))
* **store:** refuse hidden characters in a command or an address ([e583698](https://github.com/erdilatifi/lumen/commit/e5836988bcb284659f8bc89197eb2fc92f42fc53))
* **store:** refuse odd spaces in a command or an address ([958f318](https://github.com/erdilatifi/lumen/commit/958f31826c25aa6878aae0be6dac566249d8eadb))
* **store:** stop tasks and hide the conversation in one write ([d6a8de4](https://github.com/erdilatifi/lumen/commit/d6a8de46799456bcb008fd9a1959fb6249a0a3bf))
* **store:** store imported documents with the project and keep import and export limits the same ([601ab87](https://github.com/erdilatifi/lumen/commit/601ab87ceaa5bf36b95991b4918f7b50765120a9))
* **store:** take erasing up again after any stop and count what is still held ([9a2d43a](https://github.com/erdilatifi/lumen/commit/9a2d43a8100513580cff23359c6a5c9412500977))
* **store:** take nothing from a project file on trust ([fb50d6e](https://github.com/erdilatifi/lumen/commit/fb50d6efc3e5bd1ee2b129aba496f7b817e2fdea))
* take citation marks out of remembered facts ([079639f](https://github.com/erdilatifi/lumen/commit/079639f4070135476242d4a842305bbfa1ffd108))
* take the address check from where main moved it ([72f26b7](https://github.com/erdilatifi/lumen/commit/72f26b71055fd6da98e88b972c0310ef9e30a0c7))
* **tiers:** leave the catch-up and project-ranking settings out of the settings digest at their default ([6e7e6da](https://github.com/erdilatifi/lumen/commit/6e7e6da5e5d86900000fd6a7825a21ddc8148f1c))
* update zbus to the version without RUSTSEC-2026-0740 ([d3ec867](https://github.com/erdilatifi/lumen/commit/d3ec867e7fee628d566970d3f02077d0b8151ece))
* **usage:** settle a recorded model call only in its own workspace ([2afbc6c](https://github.com/erdilatifi/lumen/commit/2afbc6c093ab5f643e16cf8f6b6a9274189b02e4))
* wait for the project's tools before an agent task uses them ([ef4aff3](https://github.com/erdilatifi/lumen/commit/ef4aff36f532c0fcf560aa9a5ba45a0a3a22f4a3))
* **web:** ask for a key where the question is shown ([b8ef53a](https://github.com/erdilatifi/lumen/commit/b8ef53acfb0da303254b4bce33960deafda36afe))
* **web:** count backed sentences and blame the server only for a failed request ([5447ef5](https://github.com/erdilatifi/lumen/commit/5447ef50fa43a6e70cf22e9b098476a5b7d5d876))
* **web:** count one sentence in the singular under an answer and in its details ([8776533](https://github.com/erdilatifi/lumen/commit/8776533c3c70cff5f6f2cb6331453ec426e037b4))
* **web:** describe the marks, the two online settings and restore as the screens show them ([c12d016](https://github.com/erdilatifi/lumen/commit/c12d0165f25550281e6347041cfc85f6ff96f449))
* **web:** give both question boxes the visible form edge ([ca5a6c5](https://github.com/erdilatifi/lumen/commit/ca5a6c599ab4d4a1336542efe703eb2a8b824d72))
* **web:** give form fields an edge that can be seen in both themes ([dcd2a8e](https://github.com/erdilatifi/lumen/commit/dcd2a8ebc1602dda522fcbdd664edea33619619c))
* **web:** keep held imported text out of the form and say what uses a project ([595bff9](https://github.com/erdilatifi/lumen/commit/595bff9eded0241b73fcd358e9082f02f6d085b4))
* **web:** keep list numbers and nesting, no edit form when read-only, drop the unsaved text of a deleted result ([13cabeb](https://github.com/erdilatifi/lumen/commit/13cabebbc5cfd2ecb01787276cbaa94f002782c3))
* **web:** keep the question and its button on a phone's first screen ([9fd5807](https://github.com/erdilatifi/lumen/commit/9fd580771e43883bc6571308d908a836c9506a0e))
* **web:** let a long file name of a skill wrap ([dc4ad5a](https://github.com/erdilatifi/lumen/commit/dc4ad5ae8b597c41fac18948bf6bb9270b0f5b9d))
* **web:** name the quality metric control for screen readers ([bcd426d](https://github.com/erdilatifi/lumen/commit/bcd426dcd1767de49decad7aecfcd6b8c2068bc9))
* **web:** plain words on the Ask screen and keep the service badge on the right ([19e7098](https://github.com/erdilatifi/lumen/commit/19e709804bc00e3bbc1bc3709908e8ca7002374f))
* **web:** promise hover text only for the marks that have it ([880b795](https://github.com/erdilatifi/lumen/commit/880b7955cadc11477d1cd2f4d2de360f4be4fd16))
* **web:** refuse a start when the shown model or folder is out of date ([15cd2d6](https://github.com/erdilatifi/lumen/commit/15cd2d650ad492c50a4f57de04aaa7f2430afb00))
* **web:** say only that a program is off until its maker gives permission ([e9236a2](https://github.com/erdilatifi/lumen/commit/e9236a249325954a991a4436b4b3c24fa1b42c72))
* **web:** say that Lumen is not answering when an export cannot reach it ([3d7c960](https://github.com/erdilatifi/lumen/commit/3d7c9604287db59cf8658f7c1817e7cfdda33267))
* **web:** say what was checked and held back under an answer ([6c2ab7e](https://github.com/erdilatifi/lumen/commit/6c2ab7e6d43dbc99d85a533fa1bbcb3cf2c02803))
* **web:** show every source when two share a tag ([7cc1a45](https://github.com/erdilatifi/lumen/commit/7cc1a45f906a7991ef62a4d47ce22535509b2636))
* **web:** word an error by its kind and keep what the server said ([f2db8cb](https://github.com/erdilatifi/lumen/commit/f2db8cb9c7b1dcc7680892d6c75bfbd35e8f63ec))
* **web:** word the waiting field for both fields ([e0720b6](https://github.com/erdilatifi/lumen/commit/e0720b65a6a92a353ec09a90878c18ea416ed0c8))

## [0.1.2](https://github.com/erdilatifi/lumen/compare/v0.1.1...v0.1.2) (2026-12-06)


### Bug Fixes

* **ci:** open /v1/verify in the machine check, which runs without API keys ([5a16fdc](https://github.com/erdilatifi/lumen/commit/5a16fdcc0053fb5807b7f0bbe8401e1c858fd856))
* **ci:** open /v1/verify in the machine check; resolve O9, O37, O38 ([3c32468](https://github.com/erdilatifi/lumen/commit/3c324682895036b82a18e31fe6eb735863ef6ce9))
* **release:** bump the OpenAPI contract and web package versions with each release ([4062026](https://github.com/erdilatifi/lumen/commit/406202659657389e0d287844462ea7e32617c8cc))
* **release:** bump the OpenAPI contract and web package versions with each release ([930e988](https://github.com/erdilatifi/lumen/commit/930e98874223eef542b73e6259ecada374e100c2))
* **release:** set the OpenAPI version by text so the contract keeps its number format ([bb511e5](https://github.com/erdilatifi/lumen/commit/bb511e540f2ef58b6b929b4f2fa8a4432d7a4199))
* **release:** set the OpenAPI version by text so the contract keeps its number format ([bc2f83d](https://github.com/erdilatifi/lumen/commit/bc2f83dcb5baaef19529030c6057712ea2358482))

## [0.1.1](https://github.com/erdilatifi/lumen/compare/v0.1.0...v0.1.1) (2026-12-06)


### Bug Fixes

* **action:** keep the description within the Marketplace's 125 characters ([1d74dfd](https://github.com/erdilatifi/lumen/commit/1d74dfd79accd41c5673f46b31f3fdeb0efa9cb1))
* **release:** update Cargo.lock and the SDK's uv.lock in the release pull request ([3f01376](https://github.com/erdilatifi/lumen/commit/3f0137660146503ec197e95cbe969167c2b2c031))
* **release:** update the lock files in the release pull request ([c9840d0](https://github.com/erdilatifi/lumen/commit/c9840d05375d5887bd3f30ccd2216c40103d4945))
* **release:** upload to PyPI from a top-level workflow ([a8633e1](https://github.com/erdilatifi/lumen/commit/a8633e1a9aa76165a576b71fb117bfd674808bc5))
* **release:** upload to PyPI from a top-level workflow PyPI can verify ([ebafab6](https://github.com/erdilatifi/lumen/commit/ebafab6250c7cd0e996847880b991eb9f0a8ea06))

## [0.1.0](https://github.com/erdilatifi/lumen/commits/v0.1.0) (2026-12-06)


### Features

* **abstain:** one calibration per collection ([4a475e7](https://github.com/erdilatifi/lumen/commit/4a475e7d17b25d46a37543ec44734b3d354a1640))
* **access:** read groups on keys and collections ([8c27bcc](https://github.com/erdilatifi/lumen/commit/8c27bccdc43061c6187b8f9beadf31a0d9df609b))
* **action:** GitHub Action that installs a pinned lumen and verifies answers ([2e5eb64](https://github.com/erdilatifi/lumen/commit/2e5eb64e469c20aa5746cfb66cfda1f6ea01412c))
* **answer:** abstain when supported evidence does not address the question ([6de3e70](https://github.com/erdilatifi/lumen/commit/6de3e7005fc09891d6b53ec91a344c8c70c515f9))
* **answer:** quote whole code lines and support exact quotes without NLI ([6751a21](https://github.com/erdilatifi/lumen/commit/6751a21bfbea9f774d8c0c8923c6433b624d1af5))
* **answer:** verified-only answers, unmentioned-term abstain, whole-sentence quotes ([f87d079](https://github.com/erdilatifi/lumen/commit/f87d079025e90420fccfc2bb7ae4dce1bdeaf584))
* **auth:** add reader, editor and admin key roles ([e568bbb](https://github.com/erdilatifi/lumen/commit/e568bbb39871a1ff823e073589481cc4004708cd))
* **bench:** generate the blind gold-span validation sheets ([c8042fb](https://github.com/erdilatifi/lumen/commit/c8042fbcf825974053170f4463495dc61019abd1))
* **bench:** T7 clean-container time to first verified answer by path ([6b4214c](https://github.com/erdilatifi/lumen/commit/6b4214c103b46ea65b6e3c6a129be34aebd6047b))
* **certify:** monitor stream batches and state ([5cf4ae1](https://github.com/erdilatifi/lumen/commit/5cf4ae12e830ab911df410b41591e39d8de24058))
* **certify:** on-alarm actions and report monitor ([7941c99](https://github.com/erdilatifi/lumen/commit/7941c995848b9fafee31f8097c69a7950191272c))
* **certify:** record the generator model on issued certificates ([45c8c1e](https://github.com/erdilatifi/lumen/commit/45c8c1ec4fc202bb7519e261acedb45dc2bb21f7))
* **certify:** sampling, blind items, union labels and certificate issue ([97caeab](https://github.com/erdilatifi/lumen/commit/97caeabf99abec40d001fdafe60d232542c7cb50))
* chunk-gold study command compares chunk-ID and span gold rankings ([5468424](https://github.com/erdilatifi/lumen/commit/5468424921a6ea9c807148aed72a6643160470a5))
* **cli:** --backend on verify, serve and verify-bench ([22050a8](https://github.com/erdilatifi/lumen/commit/22050a872619d2241bf25e892df990b14ec29edd))
* **cli,server:** --assurance exact on lumen verify and POST /v1/verify ([d407851](https://github.com/erdilatifi/lumen/commit/d4078512e6434510458a59b946dd0d90df2ae83b))
* **cli:** add lumen verify with Ragas and DeepEval rows, --fail-on and offline exit codes ([ad34adc](https://github.com/erdilatifi/lumen/commit/ad34adc1041f86e3c48f890b1ee4a9bf8590afd2))
* **cli:** certify monitor, status line and --monitor ([919d123](https://github.com/erdilatifi/lumen/commit/919d123aa0fb80bf4d3d6d7357a149c43de5032f))
* **cli:** help for every command, next steps after a fallback answer ([330837b](https://github.com/erdilatifi/lumen/commit/330837b9ae273b173fb13d6ce6a89da502e0bc1e))
* **cli:** help text on every command and option, --policy updates an existing collection ([3849566](https://github.com/erdilatifi/lumen/commit/384956629221a60c0f28fffd0669fa5e99ca4415))
* **cli:** index list and index rm ([ed31d75](https://github.com/erdilatifi/lumen/commit/ed31d7559b7a25051041418cd37d95bcbaeb5624))
* **cli:** lab remap re-anchors spans between two revisions with anchor, diff and both ([c0aba45](https://github.com/erdilatifi/lumen/commit/c0aba45ff363f87c7eb42cc83558b3c2fe074942))
* **cli:** lumen certify and verify --certificate enforcement ([77b197b](https://github.com/erdilatifi/lumen/commit/77b197b2513f18823d6647c998e673c5f0131077))
* **cli:** lumen proxy ([62b5588](https://github.com/erdilatifi/lumen/commit/62b5588ec8f0cfecf36a4710cc2e30b8c2b9eaf2))
* **cli:** lumen.toml settings, config show, init and doctor ([d6eebaa](https://github.com/erdilatifi/lumen/commit/d6eebaa7bdaeb2e967e0d172ef33072ca6d453b4))
* **cli:** proxy token and check subcommands and annotate mode ([65a1b2f](https://github.com/erdilatifi/lumen/commit/65a1b2f3118c0c8988eead1ba2c8f045471aaf0f))
* **cli:** startup banner, configs found next to the binary ([5dc1781](https://github.com/erdilatifi/lumen/commit/5dc1781f288d5d4e351219ae11ff1dc27a16fc52))
* **cli:** verify --assurance high and stats ltt ([9845bd5](https://github.com/erdilatifi/lumen/commit/9845bd5f6271bbb1bb4d574fa365d4bb5be04fe4))
* **cli:** verify --stdio answers requests over pipes with one loaded verifier ([5180e4a](https://github.com/erdilatifi/lumen/commit/5180e4ac4b5ce8cea06cfc77d668b75b906e6093))
* **cli:** verify-bench rows carry the best evidence span ([b505556](https://github.com/erdilatifi/lumen/commit/b5055561a6be9809a713b9c33915f58ddaab47e7))
* **core:** cascade config for the high preset ([c0558f1](https://github.com/erdilatifi/lumen/commit/c0558f14ab4a4810d1097ea85b73307ef4586ae3))
* **core:** span math, re-anchoring, fusion, packing, abstention and stream events ([a403546](https://github.com/erdilatifi/lumen/commit/a403546a554fe0e105ebc9ca5e1ab76cf9860486))
* **deploy:** Docker image, compose profiles, k6 load test workflow ([90baa54](https://github.com/erdilatifi/lumen/commit/90baa541af2268967324079c6d6fa8ae3aaf6061))
* **deploy:** LUMEN_HOST in the image, loopback-only publish test ([f98cfb5](https://github.com/erdilatifi/lumen/commit/f98cfb59bb778bc185f7577f9173a5adccd46852))
* **engine:** detect hardware and pick a named profile at startup ([a1c2f33](https://github.com/erdilatifi/lumen/commit/a1c2f33254b04217c3b4b66bcf230e62cc83bfe2))
* **engine:** question classes, typed slots, provenance, validity, remapping, admission control and packing objectives ([740cc25](https://github.com/erdilatifi/lumen/commit/740cc25cbf645803cd5da21649ca11714da9dc54))
* **examples:** four runnable examples and a CI job that runs them with the SDK tests and quickstart check ([cac8766](https://github.com/erdilatifi/lumen/commit/cac87661bff9f6590d1df4d60819aa1ba1851d4f))
* freeze the score-external results format at version 1.0 ([f851a85](https://github.com/erdilatifi/lumen/commit/f851a8502156009732cef15f98508931d9849135))
* **ingest:** drop hidden PDF glyphs and index image alt text ([d0ced0c](https://github.com/erdilatifi/lumen/commit/d0ced0c7513d328707f6a79bf8907d04a93c21ac))
* **ingest:** fetch web pages concurrently, retry once, report skipped pages and read only the main content ([67b16c3](https://github.com/erdilatifi/lumen/commit/67b16c37c820b245dddb77ad4818d56f6aa7d7ad))
* **ingest:** loaders for folders, git and URLs; fixed, recursive, semantic and code chunkers ([964354a](https://github.com/erdilatifi/lumen/commit/964354a9c6e18613b488eab3c9b3b1c2b648a802))
* **ingest:** read PDF text and accept uploaded files ([7d98836](https://github.com/erdilatifi/lumen/commit/7d98836cb506a313de0e776ba8c6e90b47221d30))
* **ingest:** Word files, OCR for scanned PDFs, streamed folders, legacy text encodings ([0bc4b8a](https://github.com/erdilatifi/lumen/commit/0bc4b8a8c0875f012c20cf33ea0c05a9c59cd18d))
* **install:** install.sh and install.ps1 with checksum check ([200565b](https://github.com/erdilatifi/lumen/commit/200565b987a862f168387993c9a0780da6035a22))
* **lab:** add AUROC, Clopper-Pearson upper bound and cluster bootstrap ([fce0ad8](https://github.com/erdilatifi/lumen/commit/fce0ad85068fc6996c9c87ececefacf888e27844))
* **lab:** add check-claims and run it in CI with the action pin scan ([c6735e2](https://github.com/erdilatifi/lumen/commit/c6735e2eef09a8739239b5ff30add662dd4caf0a))
* **lab:** add check-readme and method-tables commands ([577bafe](https://github.com/erdilatifi/lumen/commit/577bafe2cb1f2f0c512077c8fce3c51638f11d28))
* **lab:** audit-citations checks W3C annotation citations for rot ([843ce23](https://github.com/erdilatifi/lumen/commit/843ce23efde5200d83dfd77fde6864f760025175))
* **lab:** backend-export with RAM gate, pinned hashes and contamination record ([af02222](https://github.com/erdilatifi/lumen/commit/af022227cc509f23cfbe58fb68e156f6beaadfe8))
* **lab:** bake-off v2 sample, power, report and default-backend rule ([16a63f0](https://github.com/erdilatifi/lumen/commit/16a63f00adcabd049b091c9807e29cc599cfecaf))
* **lab:** beacon-derived split salt, per-passage grouping, guarded atomic reads and length controls ([f8ae3da](https://github.com/erdilatifi/lumen/commit/f8ae3daca8e802089d72faf57dc39c053902e575))
* **lab:** blind answer audit sheets and pre-registered analysis ([391b0eb](https://github.com/erdilatifi/lumen/commit/391b0eb7e08bbccb812ec59f080763d07f63b010))
* **lab:** blind sheets and analysis for validating generated gold spans ([7a01291](https://github.com/erdilatifi/lumen/commit/7a01291a0f851a4fdc2960f84efa0ce62681c10d))
* **lab:** browser labelling page for blind audit sheets ([1b399ea](https://github.com/erdilatifi/lumen/commit/1b399ea08dca1210d2a40a04835208652c7490a5))
* **lab:** calibrate abstention on judged answers ([11e34a9](https://github.com/erdilatifi/lumen/commit/11e34a9b2bbf436f7ce4d2e7729cefaea0ac5a77))
* **lab:** calibration per question class in trust and slot-report ([a1c8507](https://github.com/erdilatifi/lumen/commit/a1c8507aa14fb99c6a530c27d84e841656268384))
* **lab:** cascade band rule, calibration primary filter and T5 report ([12d6e66](https://github.com/erdilatifi/lumen/commit/12d6e668d7fe16b17fbf047cded95895e8e9f250))
* **lab:** check relative ledger links and the launch drafts ([c0205de](https://github.com/erdilatifi/lumen/commit/c0205de5af1c02a40b649e2d2c46bb6b095e0c03))
* **lab:** code-pinned anchored commitments, audit provenance and held-out guard, stratified length controls ([fc12656](https://github.com/erdilatifi/lumen/commit/fc12656b6865f49ce0b399c7e3ffa9b82ef41cae))
* **lab:** context-error set validator, natural sampler and the M33 sets ([b8f62ac](https://github.com/erdilatifi/lumen/commit/b8f62ace66d9554503db9f154f7c707c07da4470))
* **lab:** corpus-adapted embedder pipeline with its results and a rerank depth sweep ([46aea7c](https://github.com/erdilatifi/lumen/commit/46aea7c6855ca3f4c377ceab7f7a24f9275d5ed4))
* **lab:** dated release corpus with stale rate and as-of replay ([28598d3](https://github.com/erdilatifi/lumen/commit/28598d39b55134f931f6f35dd72600f1e6e013e3))
* **lab:** evidence-recheck runs lumen evidence check on a revision corpus ([5f0cde6](https://github.com/erdilatifi/lumen/commit/5f0cde68a1693561f94a40aab72692d914931454))
* **lab:** exact-measure and exact-recheck for the registered T10 analysis ([df3adc2](https://github.com/erdilatifi/lumen/commit/df3adc2d53b75e06fc8ca5ed126e5b15e8399413))
* **lab:** extended constructed swap set and dev control pool ([53932f3](https://github.com/erdilatifi/lumen/commit/53932f3e7fe2c85ef8aa27118b7a0938d2c4f51e))
* **lab:** guards command and one-read guards-check with Clopper-Pearson bounds ([0d87e50](https://github.com/erdilatifi/lumen/commit/0d87e503bb8935f0f75e689811cc328d4f265c78))
* **lab:** held-out answer report with intervals, unanswerable-label audit and judge hand review ([e29802f](https://github.com/erdilatifi/lumen/commit/e29802f19ddc5164c9e2b6bbf63fb47fe0ea6d4e))
* **lab:** HTML cleaner benchmark on rust book chapters ([1a041bf](https://github.com/erdilatifi/lumen/commit/1a041bf37603386ac4634990a7e313e3170f54ef))
* **lab:** judge answer correctness and report the wrong-answer rate ([e141358](https://github.com/erdilatifi/lumen/commit/e14135804114c415b0139a5894cd76c896870f8d))
* **lab:** judge prompt rules shared with the claim labeller ([1e3e30e](https://github.com/erdilatifi/lumen/commit/1e3e30ec118fdc8c512f88813819024d93302d9b))
* **lab:** judge-claims runs the hosted judge prompt over a claim set ([6993f3f](https://github.com/erdilatifi/lumen/commit/6993f3f2a0d2f95608489b3d0a690116b77001fb))
* **lab:** Kaggle notebook to fine-tune and export the embedder ([4fd7ead](https://github.com/erdilatifi/lumen/commit/4fd7ead2453bb559537faa62b538474eaa06b5fd))
* **lab:** lumen-span-gold/0.1 schema and span-gold check ([a9f1dff](https://github.com/erdilatifi/lumen/commit/a9f1dffa463291182d551053ee1a6322c484b917))
* **lab:** normalised verbatim matcher, exact splitters and context windows ([528d18a](https://github.com/erdilatifi/lumen/commit/528d18a4d26f9d55cb622550ca97ee12c23003f9))
* **lab:** quality gate, conformal abstention calibration and M2 devlog ([bfd69df](https://github.com/erdilatifi/lumen/commit/bfd69df41e1d0783d1ca838c228df4b2ee1e5f9b))
* **lab:** RAGTruth QA reference splits with floor-rule sizing, frozen manifest and chained access log ([96ff76f](https://github.com/erdilatifi/lumen/commit/96ff76f3992a1960bd878d65b4932c5d8dfa04f9))
* **lab:** re-anchor gold spans before every scoring read ([3cbf0ae](https://github.com/erdilatifi/lumen/commit/3cbf0aea6bcec3daec28be29b21ea49dc57dadd4))
* **lab:** real-revision corpus, re-anchoring bench with baselines and blind label sheet ([28b5aac](https://github.com/erdilatifi/lumen/commit/28b5aaccb288b6c2f52a0501a55377eb678c3530))
* **lab:** replayed arrival-order traffic and drift from served traces ([318cd6f](https://github.com/erdilatifi/lumen/commit/318cd6f163bac1f5459fb0e26216c27bd0610e6d))
* **lab:** risk-coverage, error gates and blind claim sheets ([a8942aa](https://github.com/erdilatifi/lumen/commit/a8942aac6693f327d14abdb906cbc7d847af5198))
* **lab:** score external pipelines, skip rejected cases, wait out 429s ([f1e20a5](https://github.com/erdilatifi/lumen/commit/f1e20a550f8ae3143336c8d8ddc4f78bfb5cb6cd))
* **lab:** search pipeline configurations offline on a Pareto front ([d7ea019](https://github.com/erdilatifi/lumen/commit/d7ea019a13024ed2b497665df6cd878acd336c50))
* **lab:** self-supervised fine-tune pairs, embedder v2 ([f160c09](https://github.com/erdilatifi/lumen/commit/f160c0914d5ff4157277e57aead8bffa0da8532e))
* **lab:** span metrics, bootstrap stats, test-set generation and stage-1 runner ([8dd7bd1](https://github.com/erdilatifi/lumen/commit/8dd7bd13309cef6656955da02a11ede7693c5c8c))
* **lab:** stage 2 answers judged against the gold evidence ([523dc2c](https://github.com/erdilatifi/lumen/commit/523dc2c2cc144dac1efb27a8d61fa22a229574e3))
* **lab:** stage1 --splits scores chosen splits only ([7fef922](https://github.com/erdilatifi/lumen/commit/7fef9222f0a5f67f86a26429f183bc2f8c573a9a))
* **lab:** stage2 reads one logged tier; risk-coverage takes run names ([cacca05](https://github.com/erdilatifi/lumen/commit/cacca05dda7b6a6fa590f44ae9b54d307f01178e))
* **lab:** store the chosen calibration point in the calibration payload ([04b5e46](https://github.com/erdilatifi/lumen/commit/04b5e465ed65059345fa5723a488e389ef811491))
* **lab:** swap-t1 with the information residual and substitution flag ([3c232ea](https://github.com/erdilatifi/lumen/commit/3c232ea44f1382bdd360dd3a657c4972c2601728))
* **lab:** t9 analysis and verdict regression check ([884ef22](https://github.com/erdilatifi/lumen/commit/884ef22df85f08c4c6d91b74dda03c9793054861))
* **lab:** three-tier splits, risk contracts, mutation, attack, drift, survival, novelty and AutoLab ([76686d8](https://github.com/erdilatifi/lumen/commit/76686d8770beb38278040c9fe82dd58d75cce741))
* **lab:** training-data --adapt draws self-supervised pairs from every document ([80c6cc2](https://github.com/erdilatifi/lumen/commit/80c6cc22bf9c7f793533b5104131d580e5db8a04))
* **lab:** two-sided Clopper-Pearson interval ([5b25e90](https://github.com/erdilatifi/lumen/commit/5b25e903553ae666c168e431a50fea6ed8922e99))
* **lab:** typed-guard check-set clustering and split ([c0ab229](https://github.com/erdilatifi/lumen/commit/c0ab22949c3e4d4438fe5da4caa319d1e773c5ac))
* **lab:** uv project with pinned corpus fetch, HTTP client and latency harness ([0182446](https://github.com/erdilatifi/lumen/commit/01824467c71ce734d5ffb021e36d39d349a40a86))
* **lab:** verifier bake-off, UMAP layouts, replay export, embedding parity and training data ([e7df122](https://github.com/erdilatifi/lumen/commit/e7df122d188c150e253a044438bde289b8c0bf7f))
* **llm:** OpenAI-compatible streaming client with retries, circuit breaker, llm_policy and generation cache ([6a5e4b7](https://github.com/erdilatifi/lumen/commit/6a5e4b74f09ddd433e0194dc7768d519fc352aeb))
* **mcp:** index sources, follow jobs and cite source URIs from an agent ([a648fa5](https://github.com/erdilatifi/lumen/commit/a648fa5dac5e2d9bd4657ea2aee50164a6689da0))
* measure the verifier swap guard on number and name swaps ([6ebcc26](https://github.com/erdilatifi/lumen/commit/6ebcc265b170c27bae27eb82a2b53b61e1ca7825))
* **mock:** generation delay, reply model and file, received headers ([c2082d1](https://github.com/erdilatifi/lumen/commit/c2082d1efdeaf7be2b1069344a72237d285aa970))
* **models:** backend directories with backend.json and premise-only truncation ([ebe1844](https://github.com/erdilatifi/lumen/commit/ebe184484e2d069609cde6f45a271c58134e7cb6))
* **models:** check every downloaded model file against a pinned SHA-256 ([f029e8c](https://github.com/erdilatifi/lumen/commit/f029e8c14488127efb5ded670b114a1cd124c0bd))
* **models:** memory guard that refuses a backend that does not fit ([3cdf636](https://github.com/erdilatifi/lumen/commit/3cdf636db177173ac0ebdc7da2d172b9907c248c))
* **models:** ONNX embedder, reranker and NLI verifier with pinned revisions, hash embedder, micro-batching ([7fa22fe](https://github.com/erdilatifi/lumen/commit/7fa22fe2590cc1759fd244815f7c6281b69111d9))
* native Anthropic, Gemini, Ollama and Azure provider adapters ([79e918c](https://github.com/erdilatifi/lumen/commit/79e918c7882b1fb7c46e57c26446ff95d218d6a8))
* no_llm policy and LUMEN_NO_LLM keep every LLM away from document text ([90dd8a1](https://github.com/erdilatifi/lumen/commit/90dd8a12c317d9889da2a287c47895f368f91edd))
* **observatory:** morph across indexes by document and character range ([9b71488](https://github.com/erdilatifi/lumen/commit/9b714886f1d2f64e064270d096e8dec29d7bbdf8))
* **proxy:** certificate enforcement with model binding and provisional release ([00ebeb5](https://github.com/erdilatifi/lumen/commit/00ebeb52780237b41c70e26367facc36562fb2d2))
* **proxy:** evidence grammar with --evidence rule ([41700a0](https://github.com/erdilatifi/lumen/commit/41700a020ae9cf4107f918b5e16dcc8c1ddf422d))
* record an audit log of changes and add backup and restore commands ([593b783](https://github.com/erdilatifi/lumen/commit/593b783f228bc5ed7a8cfaef43c8572b2a4902ff))
* **reference:** freeze RAGTruth QA fit, calibration and lock splits at drand round 6665451 ([5466de4](https://github.com/erdilatifi/lumen/commit/5466de4ad8f78eda21f191768ee25b293041f8fb))
* **reference:** verify the drand BLS signature in reference-audit --beacon ([b6c0188](https://github.com/erdilatifi/lumen/commit/b6c018805d114b1f3ee3d337329d68cde8111ed6))
* **retrieval:** decompose compound questions, contextual chunks, RRF k 10 ([25e6ef7](https://github.com/erdilatifi/lumen/commit/25e6ef7891a8fa7466440352c51759e25cefd963))
* score Chroma, RAGlign and chunk-ID rules on the chunk-gold retrievals ([8ddd417](https://github.com/erdilatifi/lumen/commit/8ddd417707e3a499880b4de0c1405457df4626a8))
* **sdk:** lumen-verify Python package over verify --stdio ([181a6dc](https://github.com/erdilatifi/lumen/commit/181a6dccff7cb7172cc911188ae51536802da314))
* **server,cli:** engine with ingest, hybrid retrieval, streamed answers, claim checks and abstention; lumen ingest/query/ask ([5964d1d](https://github.com/erdilatifi/lumen/commit/5964d1d3331897c96af810ce6f7cb1c4520f1b6c))
* **server:** certificate enforcement, labelling routes and record log ([485a2ad](https://github.com/erdilatifi/lumen/commit/485a2adddb9dfcac2b3db14423db63d93fcb0742))
* **server:** high assurance through the cascade ([90aeb26](https://github.com/erdilatifi/lumen/commit/90aeb26a9722ff60aec8023d1a03d5b0b06952f6))
* **server:** HTTP API, SSE answers, MCP, OpenAI route and mock LLM ([28b2742](https://github.com/erdilatifi/lumen/commit/28b2742e1964dc41335af7646b8db952f284cfca))
* **server:** incremental event-stream parser for the proxy ([523acde](https://github.com/erdilatifi/lumen/commit/523acdebcfdce18208a9fb3785db51d41e789d62))
* **server:** monitor mount, reload and gauges ([0ac3b2f](https://github.com/erdilatifi/lumen/commit/0ac3b2f108264abe0faf7e617b12363355bcd5bd))
* **server:** proxy gate, upstream and filter path ([7959915](https://github.com/erdilatifi/lumen/commit/79599156c2b7cf534b802d5381e023fdf9ae8bf8))
* **server:** proxy inspection, token rotation and fail-open verifier warnings ([10f72ed](https://github.com/erdilatifi/lumen/commit/10f72edebc622ca48215c8cf01a5dff00aa9cfe4))
* **server:** serve POST /v1/verify behind a key with strict model, size and concurrency limits ([4a8031e](https://github.com/erdilatifi/lumen/commit/4a8031e696638446231245721d9be908fb0412dc))
* **server:** stream through the proxy and add annotate mode ([a52cfb2](https://github.com/erdilatifi/lumen/commit/a52cfb270a15595497eb35da942acf08fdaba013))
* source revisions on documents and spans, verifier swap guard ([d924627](https://github.com/erdilatifi/lumen/commit/d924627f34326c78b2be93251af31ddc32c953a4))
* **stats:** betting confidence sequence and drift e-process ([5a5a957](https://github.com/erdilatifi/lumen/commit/5a5a957b219704f765c68c4c4d9572e725af4a98))
* **stats:** exact binomial tail, Clopper-Pearson bounds and required sample size ([d63f548](https://github.com/erdilatifi/lumen/commit/d63f548127b19176da153851a1913a18bb30ad6b))
* **stats:** fixed-bet monitor with an exactly calibrated threshold ([ad32da4](https://github.com/erdilatifi/lumen/commit/ad32da44a918dabf3b02138f576f0f26297d2249))
* **stats:** fixed-sequence learn-then-test and the grounding certificate ([74f9c1f](https://github.com/erdilatifi/lumen/commit/74f9c1f27e0c9fedf0ce4b6ba48e2e6ae2170fcb))
* **stats:** lumen-stats crate with log-gamma, incomplete beta and normal quantile ([163f9f4](https://github.com/erdilatifi/lumen/commit/163f9f41d53a5c66a3880841ff57cf2e4b07b794))
* **stats:** per-stratum certificates with simultaneous delta split ([a3fc020](https://github.com/erdilatifi/lumen/commit/a3fc0205b9d1fc94988215a54e9cc25e5da14875))
* **stats:** prediction-powered mean estimate ([04a9bbe](https://github.com/erdilatifi/lumen/commit/04a9bbe880d33b4eef684330492b8afe661ee0c4))
* **stats:** reviewer miss bound from two control tiers ([d959e84](https://github.com/erdilatifi/lumen/commit/d959e8450cafd73ff26bddb6fe603c48d1454d55))
* **stats:** whole-certificate coverage simulation ([6ddced7](https://github.com/erdilatifi/lumen/commit/6ddced7c6e7871fc17978c7041f75364e8ac8c38))
* **store:** replay archived chunk revisions for as_of queries ([f45a120](https://github.com/erdilatifi/lumen/commit/f45a12097033926a96b5c20d7430893ced3b5e9e))
* **store:** SQLite metadata store, flat int8 index with float rescoring, Qdrant backend, tantivy code tokenizer, conformance suite ([4f84e47](https://github.com/erdilatifi/lumen/commit/4f84e478bebd70732d08ba01a78d339ea2d12c6a))
* **symbols:** resolve imports through #[path] modules and renamed re-exports ([c9d24a2](https://github.com/erdilatifi/lumen/commit/c9d24a2e2c786bf4e8ad9e12abc751168137733b))
* **temporal:** ingest validity flags and time words in questions ([a9f9050](https://github.com/erdilatifi/lumen/commit/a9f9050f41cff019314759081fc7903256d1c062))
* **verify:** backend tuning sets thresholds and margin ([08a6389](https://github.com/erdilatifi/lumen/commit/08a638967fa6c9bf5be8ae41d27dba7ee87e84b1))
* **verify:** batched NLI premises, clause-level partial verdicts, verify-bench, embed and .env loading ([1819370](https://github.com/erdilatifi/lumen/commit/181937043cd11b5662c974206a713d63593b2c50))
* **verify:** check requests into lumen-verify/0.1 reports with cross-sentence batching ([8caf439](https://github.com/erdilatifi/lumen/commit/8caf439956108d39301ed386b6829f7416af1c33))
* **verify:** exact assurance matcher, context rules and frozen cues ([529ae3d](https://github.com/erdilatifi/lumen/commit/529ae3dff765b751ee18aa77f8c58aaff75c51ed))
* **verify:** fit the uncertain margin on dev claims and commit the baseline input ([51cd421](https://github.com/erdilatifi/lumen/commit/51cd421e3b4790ebd0fd3fadf2299abe70b10618))
* **verify:** lumen-evidence/0.1 records, evidence record and evidence check ([39c34bd](https://github.com/erdilatifi/lumen/commit/39c34bd7fde76c61900be7db11ac6f22d53c95b3))
* **verify:** lumen-otel/0.1 export and import of evidence records ([9f2887a](https://github.com/erdilatifi/lumen/commit/9f2887a4def83435c9dcd5c13a1fbee77888cf0b))
* **verify:** red skeleton for the standalone verifier ([28b9ce8](https://github.com/erdilatifi/lumen/commit/28b9ce8addf7591d15181ee4090c1744e2eebfe0))
* **verify:** report certificate field and verifier info for binding ([331d45a](https://github.com/erdilatifi/lumen/commit/331d45afc882ae96793ca9e5ad1bf077a68aeaee))
* **verify:** report quoted, unused pairs and the verdict mix in the verify summary ([62ec178](https://github.com/erdilatifi/lumen/commit/62ec1780d42d9b80bec190e2df5e520558eed589))
* **verify:** two-threshold escalation with a lazily loaded backend ([3a1f4fc](https://github.com/erdilatifi/lumen/commit/3a1f4fcc5ac4a5a9d894a883c9568a613def29ec))
* **verify:** typed guards for numbers, units, dates, versions, identifiers and entities ([01bca30](https://github.com/erdilatifi/lumen/commit/01bca30cb7707c02d8ec3701c8bc28555b8e8f7f))
* **verify:** typed guards ship per kind; only number passed its check set ([e938f11](https://github.com/erdilatifi/lumen/commit/e938f114f6c548159014efecb6c5a43a9b1d3359))
* **web:** accept Word documents in uploads ([d4488ff](https://github.com/erdilatifi/lumen/commit/d4488ffbd15a3ab441ad23fba927cd274ed6e4c0))
* **web:** animate layout shifts and label groups in the 3D field ([37e3df4](https://github.com/erdilatifi/lumen/commit/37e3df4478ad57021491bb5b59de335c77bffc86))
* **web:** Ask, Observatory, Lab, Corpus and Settings with live and replay backends ([8a44c18](https://github.com/erdilatifi/lumen/commit/8a44c18bbcdcff83aca4a0262182cacb65c6b8be))
* **web:** default to the light theme ([16a0f76](https://github.com/erdilatifi/lumen/commit/16a0f762abb53daa2aaf2895b00bcadc3c81bbd3))
* **web:** derive observatory layouts from the corpus shape ([cc3417d](https://github.com/erdilatifi/lumen/commit/cc3417db28e169a473a28449e9cf9c529bc6852e))
* **web:** file upload, neural Observatory and instrument-panel polish ([03be47e](https://github.com/erdilatifi/lumen/commit/03be47ebfd00611b46005e07b39f9dc137b3d565))
* **web:** focus regions and points in the 3D field ([1cc50d0](https://github.com/erdilatifi/lumen/commit/1cc50d0c2086856f198efcb8d136a357a9d619a7))
* **web:** keyboard-first blind labelling view ([a58aca1](https://github.com/erdilatifi/lumen/commit/a58aca1da9b86dd5840229274df68a7e5d4eed80))
* **web:** mark contradicted sentences ([48321f4](https://github.com/erdilatifi/lumen/commit/48321f4aaf7722faa11a59d39862bcb5485cf99b))
* **web:** observatory empty states for replay and eval, and stage labels that fit small screens ([e31af3f](https://github.com/erdilatifi/lumen/commit/e31af3fdc1ae4f4f25c361c05c5ea54330847d65))
* **web:** point the dev proxy at LUMEN_API and keep the browser's origin ([7164906](https://github.com/erdilatifi/lumen/commit/7164906da4db97bf4a7b198bf1e52eb2e193b940))
* **web:** recorded replay of the rust collection ([969c936](https://github.com/erdilatifi/lumen/commit/969c936251e5cdcc360d178599c4872af92cfc12))
* **web:** say how to add an LLM when none answered ([9ef84fb](https://github.com/erdilatifi/lumen/commit/9ef84fb2fe48fcacee9bb13137d1de684a1a9db2))
* **web:** show the live answer pipeline in the corpus field ([e1e32ba](https://github.com/erdilatifi/lumen/commit/e1e32ba2f25f7baa040b64a6cc31cc20e51364ec))
* **web:** show the risk contract and evidence links in Ask and Lab ([74f0924](https://github.com/erdilatifi/lumen/commit/74f0924ab7cab330480dd6887548d2c1abdf24b5))
* **web:** strand budget for the Observatory, 50k-point frame test ([79f0829](https://github.com/erdilatifi/lumen/commit/79f082982c5a50652f48058f93718e234f0c3c16))
* **web:** tune the observatory layout, detail, labels and colour ([e3b01bb](https://github.com/erdilatifi/lumen/commit/e3b01bbfeee1189d386978c88a73c3820b83dd5b))
* **web:** withhold unsupported sentences from verified answers ([55623ea](https://github.com/erdilatifi/lumen/commit/55623ea638c3d1a4e58fe13923c6d8e0f78731a2))


### Bug Fixes

* accept single quotes and a trailing semicolon in .env values ([dad4503](https://github.com/erdilatifi/lumen/commit/dad45031e823c4b7a044ae242c57e2ba79f98a22))
* **action:** build the step summary with sed and awk instead of jq ([c1e0dac](https://github.com/erdilatifi/lumen/commit/c1e0dacc5ad22c774403348ba366e3b86f43f8b4))
* **action:** pin actions/cache by commit and name the supported platforms ([f08c677](https://github.com/erdilatifi/lumen/commit/f08c677f1994ce18a03ce84e22e2d262e54a88fd))
* **action:** split the summary sed script into expressions so BSD sed on macOS accepts it ([b54ebe4](https://github.com/erdilatifi/lumen/commit/b54ebe46a8b9092a9a6b091d4c8179d12ca0f6f9))
* **api:** unknown /v1 paths answer 404 problem details, not the web app ([3df98f4](https://github.com/erdilatifi/lumen/commit/3df98f42cb628f6ba04a7c4f89131542ea51da00))
* **ci:** build the Linux release binary on Ubuntu 24.04 and tag the wheel manylinux_2_39, as the ONNX Runtime prebuilt needs glibc 2.38 ([eafb0d0](https://github.com/erdilatifi/lumen/commit/eafb0d0833967e358bf8fe794f19d6d6ae75d356))
* **ci:** commit the T7 measure script as executable so the release dry run can run it ([225c9b3](https://github.com/erdilatifi/lumen/commit/225c9b36bb52fe51a13f0fd0ffc91d9f3f292e2d))
* **ci:** give the CPU-drawn frame check room above current runner speed ([d1430d2](https://github.com/erdilatifi/lumen/commit/d1430d2c0e033d471d5916832cf082cef2b712f6))
* **ci:** give the CPU-rendered frame check its own budget ([0d482e5](https://github.com/erdilatifi/lumen/commit/0d482e540590f3f15ee711a15ed21600307e129c))
* **ci:** link clang compiler-rt into the macOS release binary for the ONNX Runtime CoreML availability checks ([c59543a](https://github.com/erdilatifi/lumen/commit/c59543a56922d24a9d60b0a77a720ffda90a9684))
* **ci:** mark examples/engine/run.sh executable and judge Observatory frame time on the steadiest of three windows ([7188f97](https://github.com/erdilatifi/lumen/commit/7188f97c17ff2a64cb1e92a694c4803ac76d9cc9))
* **ci:** regenerate the OpenAPI spec and types for MonitorInfo, run install.ps1 tests without the parent PSModulePath ([73bd2e6](https://github.com/erdilatifi/lumen/commit/73bd2e6db622b7cdde86c8c43dd0817ceed669cf))
* **ci:** set the executable bit on benchmarks/t7/measure.sh in the index ([353c25a](https://github.com/erdilatifi/lumen/commit/353c25af967899d4f3d696a790e4c706642dcc35))
* **ci:** target macOS 14 for release binaries to match the ONNX Runtime prebuilt, build the docs without configure-pages ([f653772](https://github.com/erdilatifi/lumen/commit/f6537729cf2fd0d71f1a87c82b5d5cabc5608364))
* **cli:** name the fix in every input, model and key failure ([4e6d66b](https://github.com/erdilatifi/lumen/commit/4e6d66b697dd8abb36869aebdbff341066a3163b))
* **cli:** print abstain reasons by their wire names ([7277c12](https://github.com/erdilatifi/lumen/commit/7277c128296ab0e872e433d7a13b1d26d7df904c))
* **cli:** restore the verify command's help text ([e24b55f](https://github.com/erdilatifi/lumen/commit/e24b55f72af65f5b19e2c90069d6f0d543bd5d67))
* **cli:** say how to start when collection or index list is empty, and name the pull model ids ([3516b52](https://github.com/erdilatifi/lumen/commit/3516b52b8b0e9ae37f58bce99954f83e72d6e208))
* **core:** bold lines are not list markers when joining wrapped prose ([442e3e3](https://github.com/erdilatifi/lumen/commit/442e3e38375a34b6fe7e4b9d58f2c499e93e65ef))
* **core:** count the fuzzy re-anchor limit in code points and break exact ties on the earliest match ([6f94260](https://github.com/erdilatifi/lumen/commit/6f94260afb6e08705398e3fdbf741ba58743cbc3))
* **core:** land a span on its verbatim text when the diff widens it ([756198c](https://github.com/erdilatifi/lumen/commit/756198c472d37943233ad1080739794ce570cfbc))
* **core:** read Python docstrings as prose so extractive answers can quote them ([ed949a0](https://github.com/erdilatifi/lumen/commit/ed949a0e3795abf8b4169ecfcc1d7d24b1fb7013))
* **deploy:** copy configs into the image build stage, which lumen-verify embeds at compile time ([fd4c52e](https://github.com/erdilatifi/lumen/commit/fd4c52e8597c8397454eaa8bf57ba997a1c2d153))
* **deps:** update pin-project-lite to 0.2.19, 0.2.17 was yanked ([5e866c3](https://github.com/erdilatifi/lumen/commit/5e866c3d5a4abde613875ecbd6b63e9c5cf5fb23))
* **deps:** update url to 2.5.9 for RUSTSEC-2026-0592 ([e324c52](https://github.com/erdilatifi/lumen/commit/e324c52fb242cb5f599c9d38f3a4e17ca751ed34))
* **docs:** publish the container port on loopback only in the install page ([4302b61](https://github.com/erdilatifi/lumen/commit/4302b6111b375f597a03e641e64f4572d8da0e30))
* **engine:** load verifier models off the token path ([bb4718e](https://github.com/erdilatifi/lumen/commit/bb4718ee5b0c4d55e837feb9f22bb9804d9fc0ff))
* **eval:** context precision ranks evidence above noise ([24a690c](https://github.com/erdilatifi/lumen/commit/24a690c58f6ca00d67a88c9c55fd069609940885))
* **ingest:** accept ssh:// git URLs and say how to index a local repository ([1a6247d](https://github.com/erdilatifi/lumen/commit/1a6247dcdfa0bf86c5e3f71a8366f820c3665178))
* **ingest:** refuse IPv6 transition addresses that embed private IPv4 ([47ed35c](https://github.com/erdilatifi/lumen/commit/47ed35c3b327013065308767190566119642933d))
* **lab:** bind t9 runs on configuration, not per-report escalation counts ([a7db565](https://github.com/erdilatifi/lumen/commit/a7db565ac8822e749cbc67678149080df7e98537))
* **lab:** cascade report names xsmall and shows the load time ([a3e4ff4](https://github.com/erdilatifi/lumen/commit/a3e4ff48de05cd31f1215f177fe276d5ff209d36))
* **lab:** grade the shown text and keep failed runs out of the answered set ([ba6209d](https://github.com/erdilatifi/lumen/commit/ba6209d09af5f181d80e0a29642ead7e075e2623))
* **lab:** keep AutoLab arms tied at the cut line together ([9934703](https://github.com/erdilatifi/lumen/commit/99347037beb4b0f20e069b0aa692417f70112e26))
* **lab:** label page takes its rubrics from the audit modules ([b21c53f](https://github.com/erdilatifi/lumen/commit/b21c53f30aa4a7bbc642aa7b7ec32bc07ece8c0d))
* **lab:** name the eval sets a collection has when one is missing ([4de133d](https://github.com/erdilatifi/lumen/commit/4de133d2afaf8d41c9fdcf750982feca5c169c20))
* **lab:** name the metric behind the largest dropped-resample share and skip unreported intervals ([ff211ef](https://github.com/erdilatifi/lumen/commit/ff211ef948c2cb9edc8488ab0030cc3fb1f42721))
* **lab:** never cache empty or cut-off LLM replies; judge-claims retries unparsed rows ([ab36e69](https://github.com/erdilatifi/lumen/commit/ab36e69c0f84db3e0c78227926098003a341872d))
* **lab:** report gates that fire on nothing as silent, not passing ([535e821](https://github.com/erdilatifi/lumen/commit/535e821bbcb2d283446489e8098b0b9539c5e5b2))
* **lab:** retry idempotent requests when the server drops the connection ([3b9aa58](https://github.com/erdilatifi/lumen/commit/3b9aa58444a2eb00e9e4198051333b7f043ea16a))
* **lab:** say None when re-anchoring has no failure examples ([252fb7e](https://github.com/erdilatifi/lumen/commit/252fb7eeffe9173c6ff9020b46951800de4bb53b))
* **lab:** send the API key from LUMEN_KEY ([9ef6e7a](https://github.com/erdilatifi/lumen/commit/9ef6e7a39c91d0bc18d15c8c298be870effc312a))
* **lab:** t9 reads the logged lock export and keeps the primary ids ([44d7624](https://github.com/erdilatifi/lumen/commit/44d7624acea8540906371db6304ab29854ede63f))
* **lab:** tolerate hand reviews without a note, reject unchecked unanswerables, report hand-checked counts ([111ed0a](https://github.com/erdilatifi/lumen/commit/111ed0ab597b783f05b10b20e97c020a47762943))
* **llm:** default provider falls over to the next one in order ([edf30ec](https://github.com/erdilatifi/lumen/commit/edf30ec091425c287d5ebc950659aebc77d0ec44))
* **llm:** local providers fail fast when nothing listens ([1420580](https://github.com/erdilatifi/lumen/commit/1420580005e7fe8d4544119fc5d860e153438b9f))
* **mcp:** drop the empty note from a queued job's status ([c56260e](https://github.com/erdilatifi/lumen/commit/c56260e82215c916b17425f813177528db30da21))
* one final answer with a status on every surface ([4d40424](https://github.com/erdilatifi/lumen/commit/4d40424ca06e7babd26a16a965110b23e7c2c2f5))
* **proxy:** mark a cut stream unverified and name the fix in every failure ([332a402](https://github.com/erdilatifi/lumen/commit/332a402f4765fbeef409bfe006db6f51d762dc1f))
* refuse gold spans outside their document and clamp anchor capture ([f11847d](https://github.com/erdilatifi/lumen/commit/f11847df11c26752e3a31038c305dafc01bd2ef8))
* **retrieve:** drop not-yet-valid documents before cutting the candidate list ([88dd62a](https://github.com/erdilatifi/lumen/commit/88dd62a93088032e76541e7c827949f483910958))
* **server:** answer malformed request bodies with problem details ([ea8857e](https://github.com/erdilatifi/lumen/commit/ea8857e082c47aedb62767a9448ce96feff8747c))
* **server:** bound the rate limiter's bucket map ([03c2400](https://github.com/erdilatifi/lumen/commit/03c240062efce3c809d61b16bc3ad4ad41c6b5fc))
* **server:** extractive answers match word forms of the question ([72f4248](https://github.com/erdilatifi/lumen/commit/72f424800abf0c088302fafed758c6095613331b))
* **server:** read frontier intervals as low and high fields ([45b0ecc](https://github.com/erdilatifi/lumen/commit/45b0ecc57ccc733fa198c6110e3c3336daddfe1a))
* **server:** refuse cross-origin and rebound-host requests ([01b05c2](https://github.com/erdilatifi/lumen/commit/01b05c2c478d0d9934996bebb45ca656120581ab))
* **server:** stop gracefully on SIGTERM ([6a4eaf7](https://github.com/erdilatifi/lumen/commit/6a4eaf7e31105855bb40e333ed0316d1196ca784))
* single IO cause, Pareto label placement and stale web build warning ([a2b94fa](https://github.com/erdilatifi/lumen/commit/a2b94faaa22aea0781351c5fdaf8b3ffb438a5b7))
* **stats:** past-dip share per certificate in the coverage simulation ([66e1c70](https://github.com/erdilatifi/lumen/commit/66e1c704396329ab4518fc04d66b9d05884d08c6))
* **stats:** skip threshold steps that release no answer ([406e4fc](https://github.com/erdilatifi/lumen/commit/406e4fc99e0afd065dd0bfb535bd4bbc137d694c))
* **text:** rule labels and list markers start a new block ([c005321](https://github.com/erdilatifi/lumen/commit/c005321b186598705fc1fa8f2560b823ceadde70))
* **verify:** drop list markers from extractive answers ([402c1b7](https://github.com/erdilatifi/lumen/commit/402c1b7c3052599f311276946a0c1ae9c1b8aff2))
* **verify:** one-word swaps and negation flips contradict the evidence ([bd63b64](https://github.com/erdilatifi/lumen/commit/bd63b64aa54c17dc0684363964a3091984a3114d))
* **verify:** quote a sentence found in two sources once in extractive answers ([63aae0d](https://github.com/erdilatifi/lumen/commit/63aae0db5e4526e5572b81c10b4fd907e76408e8))
* **verify:** read hard-wrapped markdown as whole sentences ([6703bf7](https://github.com/erdilatifi/lumen/commit/6703bf7132d5e7240b2d6b8bc23bb58ece18219e))
* **web:** ask for an API key when the server needs one ([51b8696](https://github.com/erdilatifi/lumen/commit/51b869618c25255f954734e841525bd3d1f102bb))
* **web:** first-run guidance and phone layout ([5184380](https://github.com/erdilatifi/lumen/commit/518438081b0ba92788366a69feddce079764abf8))
* **web:** keep the corpus field legible at 20k points in both themes ([7039d27](https://github.com/erdilatifi/lumen/commit/7039d27473adf6a5ce6c9202b59c0f1df1b3ccc9))
* **web:** match Ask and Lab copy to the verdicts, abstentions and review state ([70ad228](https://github.com/erdilatifi/lumen/commit/70ad228ae5cd1faf0dee933ca8a1c1a6c88cdcf0))
* **web:** render the corpus field at native resolution and prefetch its projection ([8448f1a](https://github.com/erdilatifi/lumen/commit/8448f1a46bc7ba9bd381dba73878832c62fe09a1))
* **web:** replay build uses hash routes so the demo works under /lumen/demo/ ([2b661c3](https://github.com/erdilatifi/lumen/commit/2b661c39722fe4bcdc66b3a896cd4d578c2b18e3))
* **web:** show the empty state on lab tabs without experiments ([cb37cfb](https://github.com/erdilatifi/lumen/commit/cb37cfb4c70d05828d7174142e84da62425423c9))
* **web:** show the final answer by status and mark cut streams incomplete ([39a2bc2](https://github.com/erdilatifi/lumen/commit/39a2bc2342cf87e13c3dd6a7e2bd11f1a80649e1))
* **web:** stack the corpus document list on narrow screens ([d70f959](https://github.com/erdilatifi/lumen/commit/d70f95901ddeec7f1a768f86f4b220dd4c596a2a))


### Performance Improvements

* index and serve a million chunks on a laptop ([466f480](https://github.com/erdilatifi/lumen/commit/466f480123e14803e1cdcfd705a1e744d495bb67))
* **lab:** fetch snapshot blobs in one request ([5d3aa54](https://github.com/erdilatifi/lumen/commit/5d3aa54324c2de6c7d9a8a3ea3a60da55275101c))
* **models:** embed a lone query without waiting for the batch window ([0bc5611](https://github.com/erdilatifi/lumen/commit/0bc56119497924388fd51ecfb0e56a6e62f35e8b))
* **models:** score NLI pairs from many claims in one batched pass ([b089be7](https://github.com/erdilatifi/lumen/commit/b089be7430b399aaeadcd177f3c80b24fdfb8baa))
* **server:** compute the 20k-point corpus layout four times faster ([b13db25](https://github.com/erdilatifi/lumen/commit/b13db257543fdc70f043abcfe4dbd5325b3041df))
* **server:** concurrent hybrid retrieval and lock-free index cache ([9542ea6](https://github.com/erdilatifi/lumen/commit/9542ea6672556948589a9e1bad022e531db01be6))
* **verify:** check each claim against 3 premises instead of 6 ([659321b](https://github.com/erdilatifi/lumen/commit/659321b763b40bb603a95cb1b93f6fa907f552ed))
* **web:** load screens on demand ([1933e49](https://github.com/erdilatifi/lumen/commit/1933e49b15223731998cc6b29c3048e81ce527a0))


### Miscellaneous Chores

* release 0.1.0 ([e3c95f7](https://github.com/erdilatifi/lumen/commit/e3c95f751224ea745c58cd22ccfe4d88ae2c96d8))

## Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- `lumen-lab reference-audit --beacon` verifies the drand round's BLS signature against the default chain's public key (`py_ecc`), not only that its randomness is the hash of the signature.
- `install.sh` (Linux x86_64, macOS arm64) and `install.ps1` (Windows x86_64) install a released `lumen` after checking it against the release's `SHA256SUMS.txt`; `LUMEN_VERSION` and `LUMEN_INSTALL_DIR` choose the tag and folder.
- `lumen-verify` platform wheels for Linux x86_64 (`manylinux_2_39`), macOS arm64 and Windows x86_64 carry the `lumen` binary, its ONNX runtime and its configs; `python -m lumen_verify` runs the bundled binary. Each wheel is smoke-tested on Python 3.11 before release.
- The release workflow builds and checks every artifact against `deploy/release/expected-files.txt`, publishes the container image to GHCR (`image.yml`) and uploads to PyPI by trusted publishing with no stored token. Run by hand it is a dry run that never publishes and records time to the first verified answer from a clean container (`benchmarks/t7/measure.sh`).
- CI builds and tests on Linux, macOS and Windows, runs `cargo audit` and `cargo deny`, and tests `lumen-verify` on Python 3.11 and 3.13.
- Book pages: installing and releases, and a licence table for every downloadable model (checked against the registry by a test).

- `lumen evidence record` writes `lumen-evidence/0.1` records: one JSON object per verified answer, with its sources, its claims and, for each piece of evidence, a W3C `TextQuoteSelector` and `TextPositionSelector` (source-file coordinates when the passage has an offset). `--certificate` refuses records not checked under that certificate. JSON Schemas `schemas/evidence-0.1.json` and `schemas/certificate-1.json` (2020-12) with examples in `schemas/examples/`.
- `lumen evidence check` re-checks every quote in a record file against the files under `--root` with the store's re-anchoring and reports `intact`, `moved`, `changed`, `lost`, `missing` or `unanchored`; exit 1 when anything is stale.
- `lumen-lab evidence-recheck --validate data/revisions` turns each span of the revision corpus into an evidence record, runs `lumen evidence check` on the next revision and scores the verdicts against the constructed ones (`benchmarks/results/m40-evidence-recheck.md`, ledger row 69). A 12-span fixture runs in CI.
- `lumen-lab span-gold check FILE [--root DIR]` validates `lumen-span-gold/0.1` label files (one question per line, with the answering spans as selector pairs) against `schemas/span-gold-0.1.json` and, with `--root`, checks that every quote is at its position in the normalised file (`docs/span-gold.md`).
- `lumen evidence export RECORDS --otlp FILE` writes evidence records as an OTLP/JSON trace (`lumen-otel/0.1`, schema `schemas/otel-0.1.json`) with OpenInference span kinds, one deterministic trace per record; `lumen evidence import FILE` reads it back into identical records and refuses an unknown `lumen.otel.version`. Nothing is sent over the network (`docs/evidence-contract.md#tracing-export`).
- Every JSON Schema in `schemas/` is checked against the 2020-12 metaschema, and every committed example against its schema, in the Python CI job.
- `lumen proxy`: an OpenAI-compatible verifying proxy in front of any chat endpoint. `filter` mode releases only checked sentences; `annotate` mode streams the reply untouched and appends a `lumen` chunk. Every reply carries `X-Lumen-Status`, `X-Lumen-Reason` and a top-level `lumen` object. Evidence comes from tool, system and `<sources>` context by an `--evidence` rule. `--certificate` with `--on-model-mismatch provisional|block` enforces a certificate issued with `--generator`. `proxy token [--rotate]` and `proxy check` manage the client token and dry-run the evidence rule. A verifier error fails open as `unverified` with a warning.
- `lumen mock-llm` takes `--generation-ms`, `--reply-model` and `--reply-file`, and lists received `Authorization` headers at `GET /mock/received`.
- `lumen.toml` settings, `lumen config show` (each value with its source), `lumen init` with presets, and `lumen doctor`.
- `lumen verify --stdio` answers one JSON request per line over pipes with one loaded verifier.
- The `lumen-verify` Python package (`sdk/python`): `check(answer, passages)` over a `verify --stdio` sidecar that is started once, restarted once if it dies, and raises typed errors. Timings in `benchmarks/python-sdk/results.md`.
- A GitHub Action (`action.yml`) that installs a released `lumen`, checks its SHA-256 against the release sums or a pinned `sha256`, runs `lumen verify` with `--fail-on` and writes a step summary.
- `examples/` with four runnable examples (CLI verify, Python check, proxy with the OpenAI client, the Action), run by a CI job.
- Book pages: four quickstarts, LangChain through the proxy, and TLS with Caddy (`deploy/tls/`).
- Certificate monitoring: `lumen certify monitor init --label-rate` and `certify monitor add` keep a sampled label stream in `monitor.json`, watched by a fixed-bet e-process with the certificate's θ₀ = α(1 − m_u) and an exactly calibrated alarm level (false alarms ≤ δ for life). `certify status` reports `unmonitored`, `healthy` or `alarm`; `verify` and `serve` take `--monitor` and `--on-alarm abstain|exact|annotate` (default abstain, with a notice); reports carry `certificate.monitor`; `/metrics` exports `lumen_monitor_*` gauges. `lumen-stats` gains `Design`, `FixedBet`, `first_passage` and `lifetime_false_alarm`.
- `lumen certify sample|build|issue|status`: uniform sampling of answers from a collection's traces or a `--record` log, blind items with synthetic and natural controls at a randomised share capped at 20%, union-of-two labelling with flags final, and a `certificate.json` bound to the verifier, backend, calibration and settings hashes. It records the estimated reviewer miss rate m_u and its assumption. A run that cannot certify says which α would be certifiable.
- `lumen verify --certificate <file>` and `lumen serve --certificate <file>` enforce a certificate: reports carry a `certificate` field, `verified_text` keeps only sentences at the certified threshold, a mismatch is exit 5 or a refused start, and a request for another assurance preset is `409 verify/certificate-stale`.
- `lumen serve --certify <run-dir>` mounts a run for the keyboard-first blind labelling screen at `/certify` (`GET /v1/certify/items`, `PUT /v1/certify/labels/{reviewer}`); `--record <file>` appends every `/v1/verify` request and report to a local `lumen-record/1` log.
- `high` assurance (`options.assurance: "high"`, `lumen verify --assurance high`): sentences scored inside the `verify.cascade` band are judged again by `nli-deberta-v3-small`, loaded lazily once. A memory guard refuses a backend that does not fit (`503 verify/does-not-fit`, CLI exit 4); a missing one is `503 verify/backend-unavailable` (exit 3). Reports add `verifier.escalation` and `sentences[].backend`.
- `lumen stats ltt` runs Learn-then-Test over a threshold grid with fixed-sequence testing and Clopper-Pearson bounds.
- Every answer has a `status`: `verified`, `provisional`, `abstained` or `failed`. It is carried by the `done` event, the `lumen` object of the OpenAI endpoint, the MCP structured content and stored traces (migration `0007_answer_status.sql`).
- The web app shows a stream that stopped before its end as incomplete, with a Retry control.
- `lumen verify` checks answers against passages given with them, with no collection and no network: JSON, JSONL, Ragas and DeepEval rows, or `--answer` with `--passage`; `--map`, `--fail-on` and limit flags; exit codes 0, 1, 2 and 3.
- `POST /v1/verify` returns the same `lumen-verify/0.1` report. It needs an API key unless `LUMEN_VERIFY_OPEN=1`, never falls back to another model, and runs at most two checks at once.
- The `lumen-verify` crate holds the claim checker and the request and report types, with no network dependency.
- A fifth verdict, `uncertain`, with reason codes, for standalone checks; the margin is fitted by `lumen-lab margin` on dev claims.
- `lumen-lab verify-input` writes the baseline input from labelled claims.
- `lumen-lab reference-*` imports RAGTruth QA as external human-labelled reference data, pinned by URL, size and SHA-256, with its licence and published agreement recorded. It sizes fit, calibration and lock splits by the floor rule, splits by question group with a salt drawn from a committed secret and a drand beacon round, freezes them in `benchmarks/reference/ragtruth-qa.json`, and logs every read in a hash-chained access log.
- `reference-audit` checks the log chain, the split's provenance and the read rules; `--no-heldout` fails on any calibration or lock read. CI runs the audit without it, because the preregistered held-out reads are in the log.
- `reference-baseline` scores `lumen verify` reports on the fit split: answer and sentence AUROC, risk-coverage, the verdict operating point with a Clopper-Pearson bound on primary responses, length and model controls, and cluster-bootstrap intervals.
- `--assurance exact` on `lumen verify` and `options.assurance: "exact"` on `POST /v1/verify` release a sentence only when it appears word for word in a passage and no context rule (partial quote, entity, attribution, condition, negation, scope, repeated) fires. No model runs. New reasons `not_verbatim` and `context_*`; the report carries `verifier.assurance`.
- `lumen-lab exact-recheck` re-derives exact reports in pure Python and lists every difference; `lumen-lab exact-measure` runs the pre-registered T10 analysis and the coverage on the fit split.
- Typed guards for six kinds of mismatch between a claim and its evidence: number, unit, date, version, identifier and name. Only the number guard ships on, after it passed its pre-registered check set; the others are built and tested but fire only in `lumen lab guards`. A fired guard marks the sentence `contradicted` with its `*_mismatch` reason. Quoted sentences skip the guards.
- `--backend <name>` on `lumen verify`, `lumen serve` and `lumen lab verify-bench` picks the NLI backend; each backend directory carries a `backend.json` with its thresholds and margin. `--verifier` is an alias.
- `lumen-lab backend-export` exports candidate backends to ONNX behind a RAM gate, with pinned upstream revisions and file hashes and a contamination record read from each model card.
- `lumen-lab guards-set` and `guards-check` build the typed-guard check sets and read their test half once; `swapset` and `swap-t1` build the extended swap set and test T1 on its test half.
- `lumen-lab bakeoff-sample`, `bakeoff-power` and `bakeoff-report` run the pre-registered backend bake-off on a registered sample of the RAGTruth QA fit split: AUROC and AURC with cluster-bootstrap intervals, typed-guard false fires, a monotone combiner (exploratory) and the default-backend rule.
- The `lumen-stats` crate holds the statistics behind risk-controlled release, in pure Rust with `thiserror` as its only dependency: Clopper-Pearson bounds and required sample sizes, a two-tier reviewer miss bound from hidden controls, fixed-sequence Learn-then-Test, the grounding certificate with its δ split and sensitivity table, per-stratum certificates, a prediction-powered mean estimate, a betting confidence sequence and a drift e-process. Values match SciPy and published examples to 1e-9.
- `cargo run --release -p lumen-stats --example coverage` runs the whole-certificate coverage simulation and writes `benchmarks/stats-coverage/`.
- `python/tests/test_stats_parity.py` keeps the lab's Clopper-Pearson bounds in step with the crate's fixtures.

### Changed

- Every surface shows one final text decided by the status: the verified answer, the abstain notice, or a provisional answer prefixed with "Unverified draft: unsupported sentences are not removed." A failed answer is an error everywhere.
- **Breaking:** OpenAI streaming clients receive the final text in one chunk once checking is done, not token by token. Keep-alive comments are sent while the answer is checked.
- **Breaking:** a failed OpenAI stream ends without `[DONE]`.
- **Breaking:** `lumen ask` prints only the final text on stdout, and stderr shows progress, never the draft. It exits 2 when it abstains and 1 on an error; both used to exit 0. `--json` keeps its shape, apart from the new `status` field.
- **Breaking:** a provider stream that ends without `[DONE]`, or stops at the token limit, is an error, not an answer.
- The MCP text of a provisional answer starts with the provisional prefix.
- Provenance export: `prov:value` is the shown text, not the draft.
- Promote-to-eval refuses failed traces.
- The lab graders score the shown text, and failed runs leave the answered set. Earlier results were graded on the full draft; their result files say so.
- The audit sheet commands refuse to overwrite a sheet that already holds labels.
- Web `AskState.status` gains `incomplete`.
- A sentence decided clause by clause now scores its weakest clause and takes its evidence from the clauses. A numbered claim held by its clauses stays supported, and engine verdicts for such sentences can change.
- NLI pairs from every sentence of an answer are scored in one batched pass.
- `ClaimCheck` gains `clause_decided`. `lumen lab verify-bench` rows gain `status` and `contradicted`.
- The GitHub Action's step summary is built with `sed` and `awk`; it no longer needs `jq`.
- `lumen collection list` and `lumen index list` with nothing to list say on stderr how to index a first collection. `lumen pull --help` names the verifier and embedder ids.

### Unchanged

- `nli-deberta-v3-xsmall` stays the default NLI backend: in the bake-off the gain of `nli-deberta-v3-small` was not above zero (`benchmarks/bakeoff-v2/report.md`).
- The native `/v1/query` stream still sends draft tokens as they are generated, followed by `done`.

### Compatibility

- A Rust client that deserializes `Done` with `deny_unknown_fields` would reject the new `status` field. No such client exists in this repository.
- Traces stored before migration 0007 get their status derived from the stored `abstained` flag when replayed.
