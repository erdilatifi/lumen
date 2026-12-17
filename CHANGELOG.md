# Changelog

## [0.2.0](https://github.com/erdilatifi/lumen/compare/v0.1.2...v0.2.0) (2026-12-17)


### Features

* **adapter:** scan the G1 claims with rare trigger tokens and refuse a backdoored candidate ([f3c3541](https://github.com/erdilatifi/lumen/commit/f3c3541febce126c1f1bdcafbfbe64b013c5581b))
* **bench:** add harnesses for premise selection, sentence rules, calibration, cascade and judge ([58b5d9f](https://github.com/erdilatifi/lumen/commit/58b5d9f406768deb3e5b6330c83831c3df1549d8))
* **bench:** harnesses for premise selection, sentence rules, calibration, cascade and judge ([52cdad2](https://github.com/erdilatifi/lumen/commit/52cdad237ac3793d6c8fe6ca9424afe604f13adf))
* **bench:** LLM-AggreFact head-to-head harness, workflow and report ([776be74](https://github.com/erdilatifi/lumen/commit/776be74c4341736305675219d9f44aea494ae0f7))
* **bench:** measure RAGTruth release risk for Python-side scorers and refit the shipped combiner ([8a16683](https://github.com/erdilatifi/lumen/commit/8a166837018e3f426ac70729f0ba1e39126de1fb))
* **bench:** RAGTruth release risk for Python-side scorers; refit the shipped combiner ([453bbf1](https://github.com/erdilatifi/lumen/commit/453bbf15bdb9938c9f67f4937495c4fab06c67bd))
* **bench:** score the product's own verdicts in ragtruth_risk and run premises.py on 4-core runners ([1363275](https://github.com/erdilatifi/lumen/commit/13632754f41b500ee9ee339341877038c80a9765))
* **capeval:** add the harness self-checks and repair NannyML and AlignScore ([fe5ad55](https://github.com/erdilatifi/lumen/commit/fe5ad55ea529d4a2fdf557254606360f04a02d3e))
* **capeval:** check C15 end to end with the labeller cap and the trigger scan ([9d5df26](https://github.com/erdilatifi/lumen/commit/9d5df2671b09e741269bf359c4cb3e27cc790bd2))
* **capeval:** rebuild the checks against the merged engine and add Venn-Abers ([fe0c9af](https://github.com/erdilatifi/lumen/commit/fe0c9af348d588dc0ba366c65d832bc9e0ddcbe6))
* **ci:** require a DCO sign-off on pull requests; settle O1, O40, O44 and O45 ([479c782](https://github.com/erdilatifi/lumen/commit/479c782546db44e94e180a3cc8c8a0272b1cc05f))
* **ci:** require a DCO sign-off on pull requests; settle O1, O40, O44 and O45 ([281af99](https://github.com/erdilatifi/lumen/commit/281af994036898e185f2a95c7c4fb6fcba149ff3))
* claim review queue with blind labels and planted controls (S2) ([06cd084](https://github.com/erdilatifi/lumen/commit/06cd084ff109e261d4c0699ab5383339aebb0f9c))
* close the open items that need no owner (M53) ([53494ca](https://github.com/erdilatifi/lumen/commit/53494caa7a0277d6a6ecbf964b3051e542212d8e))
* **lab:** add the capability evaluation harness ([27307ec](https://github.com/erdilatifi/lumen/commit/27307ecd44e5d130db0ab25b390d8728821ecd9a))
* **lab:** banded learn-sim input, V2 rerun command and a Linux reproduction workflow ([8b13f02](https://github.com/erdilatifi/lumen/commit/8b13f02ee05c68e8be09fc0bb6a324cb541331ac))
* **lab:** capability evaluation harness ([93421ab](https://github.com/erdilatifi/lumen/commit/93421abb7b69254ec364444dc88488f3b049b170))
* **lab:** control difficulty profile for the label simulator ([beed4f3](https://github.com/erdilatifi/lumen/commit/beed4f313de86add454db1e0019aa9dbef609c96))
* label model with anchored Dawid-Skene and trusted-label acceptance (S3) ([f8edc1e](https://github.com/erdilatifi/lumen/commit/f8edc1e4843c4b156c243fa9a1092a02372d4636))
* label model with anchored Dawid-Skene and trusted-label acceptance (S3) ([4e8e1d6](https://github.com/erdilatifi/lumen/commit/4e8e1d6eb9d150f0931d291f23f8f2680f201980))
* **lab:** learn-sim checks, PM-2 sweep, CI smoke job ([4d46f7e](https://github.com/erdilatifi/lumen/commit/4d46f7e453416855bde2aed97f3eab96a8aa2c5e))
* **lab:** learn-sim harness with labeller simulators, arms and metrics ([d9430aa](https://github.com/erdilatifi/lumen/commit/d9430aa1f49540b29c5f3e9c2932fadb1c51ea60))
* **lab:** near-duplicate scan over logged RAGTruth exports; M55 resolves O12 and O23 where the freeze allows ([9176d98](https://github.com/erdilatifi/lumen/commit/9176d9862914d8d30d946677d293021f8fbbd9bd))
* **lab:** regrade saved answers on the shown text; M23 dev-tier regrade ([65881d9](https://github.com/erdilatifi/lumen/commit/65881d96d5b011c98b9fc2e5aca50e73ce44b665))
* **lab:** score retrieval on the tier a trust run reads, and add the confirm-read script ([fee7a92](https://github.com/erdilatifi/lumen/commit/fee7a9246a9729abeed33362bcee7e03bf8f6467))
* learn-sim benchmark harness and preregistration (S4) ([b4697ba](https://github.com/erdilatifi/lumen/commit/b4697baf88a68ffff48d148e6529982bd9c76ad4))
* **learn:** add the L2 retrieval re-ranker with replay and end-to-end gates ([cfdd418](https://github.com/erdilatifi/lumen/commit/cfdd418e9feae9fe5376742537a844f6c0bdc382))
* **learn:** add the L3 adapter trainer, rehearsal and Fisher formats, and label export ([45bdde5](https://github.com/erdilatifi/lumen/commit/45bdde5e525e9f7caf8d663de88c1b3701514184))
* **learn:** cap each labeller at 25% of the weight of every fit and gate set ([6a03672](https://github.com/erdilatifi/lumen/commit/6a03672b80c9dca7b394e3621f1a0503dd6afbbf))
* **learn:** deep review fixes for the self-learning feature ([b5ab808](https://github.com/erdilatifi/lumen/commit/b5ab8081c3749df14ccad42df536336a292cd682))
* **learn:** difficulty-matched controls and band-aware labeller reliability (S4b) ([74122c1](https://github.com/erdilatifi/lumen/commit/74122c14836002692853377f9cdde19d8a9474e7))
* **learn:** episodic memory, error routing, probes and nightly consolidation (S5b) ([0455d6c](https://github.com/erdilatifi/lumen/commit/0455d6c26af2abea1dc80a16c854e51d82653986))
* **learn:** evolve learning recipes and gate them as a Clock 2 challenger ([9f38d7e](https://github.com/erdilatifi/lumen/commit/9f38d7ef3bdc0401743687e107617337f32d3f89))
* **learn:** gate and shadow re-rankers, promote adapters, delete traces, enforce package limits ([382e3b7](https://github.com/erdilatifi/lumen/commit/382e3b79a9676cc824fa905b4ad83ef5880adf2b))
* **learn:** L3 adapter trainer, pack and Fisher formats (S7, part 1) ([e70ef5f](https://github.com/erdilatifi/lumen/commit/e70ef5f7c9fe783ff270bd86458e876b91b29367))
* **learn:** memory, routing, probes and consolidation (S5b) ([2760f73](https://github.com/erdilatifi/lumen/commit/2760f73600128dc253732dc1280ae82c008be5db))
* **learn:** opt-in sharing of reviewed claims as a signed local package (S8) ([7f73a64](https://github.com/erdilatifi/lumen/commit/7f73a648bf651babec7a3383bbb5590bf9bfd7fa))
* **learn:** opt-in sharing of reviewed claims as a signed local package (S8) ([e4f6e51](https://github.com/erdilatifi/lumen/commit/e4f6e512893bafeb303240132875429f28a8de32))
* **learn:** per-labeller weight cap and trigger-scan probes (C15) ([92ca6f5](https://github.com/erdilatifi/lumen/commit/92ca6f5b50a96a6e110029d8e88c67604f8c68d7))
* **learn:** recipe evolution and the recipe challenger (S10) ([095fbcc](https://github.com/erdilatifi/lumen/commit/095fbccd3172abcee716aa80ed09351266ccf2b6))
* **learn:** run a candidate verifier adapter in shadow beside the shipped checker ([5c32bc1](https://github.com/erdilatifi/lumen/commit/5c32bc19e8038f584f07b8b58e05e59ae197a4f5))
* **learn:** S6 L2 retrieval re-ranker with replay and end-to-end gates ([d06cee5](https://github.com/erdilatifi/lumen/commit/d06cee50b0f0b1e77c45b84f2e9593f80c5e6daa))
* **learn:** S7 part 2: shadow verifier (G5) and the L3 adapter arm in learn-sim ([2fe1f0c](https://github.com/erdilatifi/lumen/commit/2fe1f0c8cdc9b99bee53f02c88437906aedc288f))
* **learnsim:** build the rehearsal pack and Fisher file in CI and train the S7 arm with them ([21ebc5c](https://github.com/erdilatifi/lumen/commit/21ebc5ceb800e55bcc146e6c06ed9386b26e670b))
* **learnsim:** evaluate the real adapter learner for S7 on Linux CI ([7fe9912](https://github.com/erdilatifi/lumen/commit/7fe99121b58edccd2f9e303bade3d7f26963a8d1))
* **learnsim:** report the largest labeller share of each H5 run ([9b85ce2](https://github.com/erdilatifi/lumen/commit/9b85ce2077f70ef5a3df9261feee74c09c24a282))
* **models:** commercially licensed default embedder and cross-encoder (O1) ([2e28f37](https://github.com/erdilatifi/lumen/commit/2e28f3785fbe33fed4666910b4e7a377c47b2731))
* **models:** hardware tier layer (accelerator axis, lumen profile, HT0 harness) ([b83e236](https://github.com/erdilatifi/lumen/commit/b83e236b101baaeb1856bbc44269da1965163e58))
* **models:** hardware tier layer with the accelerator axis and the HT0 harness ([cfaf1da](https://github.com/erdilatifi/lumen/commit/cfaf1daab69733cf3adf2fa03d80c6d4b40fcf34))
* **models:** let verify.model name an LLM judge in backends/&lt;name&gt;/judge.json ([9137b44](https://github.com/erdilatifi/lumen/commit/9137b44959eabc62cc6138aaa755d78a304cc473))
* **models:** make IBM granite the default embedder and cross-encoder ([295f3df](https://github.com/erdilatifi/lumen/commit/295f3df4f151d1bf4084e3595323ec48621f3522))
* **models:** register commercial-candidate cross-encoders and a relevance-gate replay ([c0ad404](https://github.com/erdilatifi/lumen/commit/c0ad404640f2016cee89abdbad536c9f4279447e))
* per-collection calibration, certified thresholds and gate runner (S5) ([4266436](https://github.com/erdilatifi/lumen/commit/42664363fde6aff9444689f2b463a04774b97f0a))
* **proxy:** retrieval, citations, not-found and claim feedback ([e2c8cd3](https://github.com/erdilatifi/lumen/commit/e2c8cd3271cdb36c89b46e30a3ecf512d7c826d7))
* **proxy:** search collections, cite sources and take per-claim feedback ([8a12538](https://github.com/erdilatifi/lumen/commit/8a12538aca43abd9a00100f9f06be8d73985ad56))
* **release:** add a Linux aarch64 wheel and test every extra from the built wheel ([60e82a1](https://github.com/erdilatifi/lumen/commit/60e82a14a18231f041cfcd1dc9d069f73c902cbc))
* **sdk:** download a missing verifier on the first check ([e06bfd9](https://github.com/erdilatifi/lumen/commit/e06bfd9258fa28494a8f6c2e1d096722693c2160))
* **sdk:** install gaps for 0.2.0: auto-download, Python 3.9+, Linux aarch64, extras from the wheel ([db12efb](https://github.com/erdilatifi/lumen/commit/db12efbbae21c6bdc68e0e10c6406d1bf7a30e73))
* **sdk:** lumen-verify integrations (pytest, LangChain, LlamaIndex, Haystack, Ragas, DeepEval) ([0371e06](https://github.com/erdilatifi/lumen/commit/0371e068f09d7680c3eb3850a5b197b61d0b0272))
* **sdk:** pytest plugin and adapters for LangChain, LlamaIndex, Haystack, Ragas and DeepEval ([0214660](https://github.com/erdilatifi/lumen/commit/0214660ceb685af0da96b66b802d8105d34b9884))
* **sdk:** support Python 3.9 and 3.10 ([8c3b78d](https://github.com/erdilatifi/lumen/commit/8c3b78d8703408359edf675785a5194a248174c3))
* serve learning status, add the learn-sim L1 arm and show cuts in the Observatory (S5) ([0d676d8](https://github.com/erdilatifi/lumen/commit/0d676d87894889d9e3c7be130a993c31f6920e18))
* **server:** judgements, blind review queue and planted controls API ([7d4c8b2](https://github.com/erdilatifi/lumen/commit/7d4c8b295064ab59fb3d3edc09c3934150dc87ae))
* **server:** verifier session replicas and MCP tool names in the audit log ([db174d7](https://github.com/erdilatifi/lumen/commit/db174d71a2bae4b5ef4f78f3e1e77ccc51107c02))
* **stats:** add per-collection calibration, certified cut, drift control and artefact gates ([b4b1b8c](https://github.com/erdilatifi/lumen/commit/b4b1b8cdf923254a791fcd3df5fdfc6a6e7d28f0))
* **store:** add artefact registry, champion pointer, rollback and per-collection learning step ([82a3f5b](https://github.com/erdilatifi/lumen/commit/82a3f5be5e26b3235cb74ecb5a4f6beec80ec277))
* **store:** claim capture and learning schema (R6b) ([2f72257](https://github.com/erdilatifi/lumen/commit/2f72257de255e1e8abbe551c7945741b8320aecd))
* **store:** claim capture and learning schema (R6b) ([70fc3f6](https://github.com/erdilatifi/lumen/commit/70fc3f6d4ba18ad66422e481c74c294952686519))
* **store:** review items, labeller mapping and settings for the review queue ([8d4d929](https://github.com/erdilatifi/lumen/commit/8d4d9294bae558dcd41117f4f66db7ff48f7dd52))
* **trainmcp:** keep trained weights private and free tiers non-commercial ([38d23fc](https://github.com/erdilatifi/lumen/commit/38d23fcb0500f0720542ec3bd406cc1ef443dcfd))
* **trainmcp:** start free GPU training from a local MCP server ([0c65f27](https://github.com/erdilatifi/lumen/commit/0c65f27100a1e4ba14f232e97f46f4caca0c2253))
* **trainmcp:** start free GPU training from a local MCP server ([2fa63c5](https://github.com/erdilatifi/lumen/commit/2fa63c594001e71fad91df2c0688d94e94a93d88))
* **verify:** combiner module (ships inert), two-sided report, stage 8 variant B ([916279b](https://github.com/erdilatifi/lumen/commit/916279b9fbc6d4b71765a0839326a7c5863aed1f))
* **verify:** fit the NLI uncertain margin on LLM-AggreFact dev, 0.45 to 0.05 ([76a696a](https://github.com/erdilatifi/lumen/commit/76a696a621abb4ce11a3e59d0c55d57645ff3149))
* **verify:** per-sentence combiner module, request-local novelty signals and options.signals, inert until weights are committed ([0b30651](https://github.com/erdilatifi/lumen/commit/0b306516951eb12cf740e53ae89e91cee5633f9e))
* **verify:** read a set-cover premise behind the spread gate ([5f16610](https://github.com/erdilatifi/lumen/commit/5f1661021b91fa85ddb4b8ba1a8d7e025d6e354c))
* **verify:** read the whole document and refit the uncertain margin under a 5% release-risk cap (M57) ([f429843](https://github.com/erdilatifi/lumen/commit/f429843da3f2f97f11dfdd0281442ec8660c1abc))
* **verify:** read the whole document in overlapping chunks when sentences are not decisive ([7e93dbd](https://github.com/erdilatifi/lumen/commit/7e93dbdc2b752a090a623c784d55f4b0a25f0523))
* **verify:** ship the unit guard (grounding stage 4) ([6360cfd](https://github.com/erdilatifi/lumen/commit/6360cfd302a6bab839e797b37b288ab273aa0d00))
* **verify:** ship the unit guard (second read of the check-set test half) ([923adf8](https://github.com/erdilatifi/lumen/commit/923adf885082ecb23e650f7a68c25f69030dfa0a))
* **verify:** widen unit, date, version and identifier parsing in the typed guards ([9c90ac6](https://github.com/erdilatifi/lumen/commit/9c90ac6b3a8834e6ccad0f4a1840f86f481fb817))
* **web:** claim judging, review screen and daily budget setting ([076cbe4](https://github.com/erdilatifi/lumen/commit/076cbe4259053b7c345a19905146e20741cf7961))


### Bug Fixes

* **adapter:** recompute layer activations in backward so BitFit and LoRA train within 2.0 GB ([cac2218](https://github.com/erdilatifi/lumen/commit/cac2218c6e7211cfc05bd2459308199b9576b890))
* **adapter:** scan the model-alone verdicts for triggers ([db277a8](https://github.com/erdilatifi/lumen/commit/db277a854e39fc9451c3efaeff8c0cd12f51d48d))
* **api:** describe /v1/verify spans and errors as the server sends them ([bce8011](https://github.com/erdilatifi/lumen/commit/bce8011e3dbb1d9de6ebe4262bf4d2f08bb6912c))
* **api:** drop the untested 500 from the /v1/verify schema ([502b9c0](https://github.com/erdilatifi/lumen/commit/502b9c0bf02748ec5f29e6b31ef3afc3dc743d8a))
* **api:** regenerate the OpenAPI contract for sentence signals ([a478597](https://github.com/erdilatifi/lumen/commit/a478597d94e83244d319695552e11ec94ea6e541))
* **bench:** add accelerate, which loading HHEM needs ([621f3b6](https://github.com/erdilatifi/lumen/commit/621f3b6ba0dd19ee2dc29bfff797cfe2b7dbc981))
* **bench:** aggrefact harness runs on Python 3.11; risk-coverage and product-combiner scripts ([3dbf54a](https://github.com/erdilatifi/lumen/commit/3dbf54a574be0fc2c9eb2f18e00301d3796980de))
* **bench:** create the report folder; score up to 1000 claims per subset ([99bdd0a](https://github.com/erdilatifi/lumen/commit/99bdd0ad1d474de911d6d6ca84f51edf882d5b95))
* **bench:** one checker per job in four chunks, with a memory cap and peak RSS ([a754f75](https://github.com/erdilatifi/lumen/commit/a754f75b9c0cf90255e38c801cadb681968d4a32))
* **bench:** premises.py applies the product's guard blocks by default ([42196dc](https://github.com/erdilatifi/lumen/commit/42196dc19c30b803816c973a754ef6d0af5d5559))
* **bench:** premises.py follows the product's selection and takes its sentence splits ([0ff1e13](https://github.com/erdilatifi/lumen/commit/0ff1e13028b9dcf377b5be870325d84acd0e53eb))
* **bench:** premises.py keeps the two long chunks it scores as candidates for the later steps ([0b29a24](https://github.com/erdilatifi/lumen/commit/0b29a244ae1ba479d1167f57077e369155786342))
* **bench:** premises.py puts the question in front of weak premises, as the product does ([d01cec5](https://github.com/erdilatifi/lumen/commit/d01cec525cffbd1540ce99d37a6354fb045c8f3a))
* **bench:** route the cascade sentence by sentence, as the product does ([bdc0d4d](https://github.com/erdilatifi/lumen/commit/bdc0d4de82c125c4b94138df2580f95afbc86538))
* **bench:** signals request only when the sidecar is there; leave the unmerged stage 8 README table out ([0820cc7](https://github.com/erdilatifi/lumen/commit/0820cc76d21a16c55fdaaaa3860517cfc284a698))
* **bench:** start the splitter without the newline argument Popen does not take ([d079b6f](https://github.com/erdilatifi/lumen/commit/d079b6fc3f05a02b7b921783f258586059cbace5))
* **capeval:** detect the loopback-only namespace from the namespace itself ([4ece147](https://github.com/erdilatifi/lumen/commit/4ece147c75e6576b722138588d76af9c8db18c69))
* **capeval:** follow the design's fp32 fallback in C14, stratify by seed, whole floor sets, tighter leak guard ([ab9279b](https://github.com/erdilatifi/lumen/commit/ab9279b4ac2ab40b322cd5ae5cafad816a106742))
* **capeval:** give AlignScore the spaCy model it loads ([53f3097](https://github.com/erdilatifi/lumen/commit/53f309758a737d210fe3ce38aaf1424fd2d3221d))
* **capeval:** repair the steps and rivals that failed their first CI run ([a2d30a3](https://github.com/erdilatifi/lumen/commit/a2d30a34e0e6f923776c1589fe3e2a075296367b))
* **capeval:** scan the shipped checker, not the lexical stand-in ([24712dd](https://github.com/erdilatifi/lumen/commit/24712ddba56ad71491b6d8021002020aee09043e))
* **ci:** drop a stray control character from the machine-checks package list ([53b8898](https://github.com/erdilatifi/lumen/commit/53b889898150abf7f7be5c7fd88ae9be39fe5730))
* **ci:** measure the head binary in verify-speed, not base rebuilt over it ([b40ac68](https://github.com/erdilatifi/lumen/commit/b40ac68c5d9ea4945932e4a67038fcc3cdde8bd0))
* **ci:** update yanked serde 1.0.229 and extract zip without unzip on Windows runners ([9aa3ca6](https://github.com/erdilatifi/lumen/commit/9aa3ca6add2ab8b3e82e1383ad92cd65093b8a04))
* **ci:** update yanked serde and extract zip without unzip on Windows ([73717e1](https://github.com/erdilatifi/lumen/commit/73717e151d760fa4eca3356913a3c2f37396ce8c))
* **cli:** honour configured hosts and refuse options that would be ignored ([ef309d0](https://github.com/erdilatifi/lumen/commit/ef309d01027db7846bd1f90fb54b20f488e0942f))
* **config:** reject unknown keys in pipeline and provider files ([feee15a](https://github.com/erdilatifi/lumen/commit/feee15a845d9b673516f4380a4ed576bda3f4850))
* **deps:** update serde_json to 1.0.157 for RUSTSEC-2026-0649 ([90756e2](https://github.com/erdilatifi/lumen/commit/90756e252913d8a7ec3d45ed10857e1e4ba190a7))
* **deps:** update serde_json to 1.0.157 for RUSTSEC-2026-0649 ([5ed3dc8](https://github.com/erdilatifi/lumen/commit/5ed3dc8cc64bab0d1466ade305204d30d48f6012))
* difficulty-matched controls and band-aware labeller reliability (S4b) ([f1eb77e](https://github.com/erdilatifi/lumen/commit/f1eb77e884e30df2e16b1146419b3717d8954a1d))
* **ingest,llm:** explain git failures, keep split characters whole, expire a stuck trial ([75a80cf](https://github.com/erdilatifi/lumen/commit/75a80cf944c6b8ba3ab14089f3541c7c872e5488))
* **ingest:** honour .gitignore and return MCP index jobs at once ([2629cdd](https://github.com/erdilatifi/lumen/commit/2629cddbc0490e068ecdc9134d48d1f3a1966a26))
* **ingest:** leave out files git ignores and return MCP index jobs at once ([715f341](https://github.com/erdilatifi/lumen/commit/715f3416c6061447c8a90fdac00527fd60eb72b3))
* **ingest:** survive hostile documents and read fetched files by type ([e098ffe](https://github.com/erdilatifi/lumen/commit/e098ffec2d61f3dd9dff1474d3972ac3318dff98))
* **lab:** add onnxscript to the backends extra, which torch's ONNX exporter now imports ([db013e9](https://github.com/erdilatifi/lumen/commit/db013e93aa7000ed6dc0bbcd60d7c96a530a5149))
* **lab:** export the T5 backend with the TorchScript exporter ([ad92aa7](https://github.com/erdilatifi/lumen/commit/ad92aa7c0ecf3f39d1bd7951c3028567e37b4688))
* **lab:** refuse a reference read while the access log has uncommitted lines ([9dc7a6a](https://github.com/erdilatifi/lumen/commit/9dc7a6ac8b638ffe28ba8d30ddb4f577673ed173))
* **lab:** repo-relative provenance and compact learn-sim results ([daca5b2](https://github.com/erdilatifi/lumen/commit/daca5b226462aa162924873f9575940a1ac07b46))
* **lab:** tie the T5 encoder embedding to the shared weights when exporting HHEM ([6ae0f81](https://github.com/erdilatifi/lumen/commit/6ae0f811655341bb59bac2660ef13723a643069f))
* **learn:** band claims against the cut that produced their verdict ([ea9bce7](https://github.com/erdilatifi/lumen/commit/ea9bce7fa959d3a527574fe4ea986c70efa03538))
* **learn:** carry the memory mark beside the claim so lumen-verify stays untouched ([f13be97](https://github.com/erdilatifi/lumen/commit/f13be973a8802164263353735a7b1d47c7451a6f))
* **learn:** correct the S5 recipe's certificate, gate reads and monitor order ([0a5afe3](https://github.com/erdilatifi/lumen/commit/0a5afe3879dd0406385d07c914e8bd3ff0770f67))
* **learn:** gate and serve remembered verdicts, harden consolidation and fix the S5b memory look-ahead ([4b18e2d](https://github.com/erdilatifi/lumen/commit/4b18e2d6a4c5ce6ef5b308934b8f878852fd597d))
* **learn:** keep re-ranker order, labels and gates consistent with serving ([75de7b8](https://github.com/erdilatifi/lumen/commit/75de7b84f1e62c4dce66f5e3ec362dc74d1e01c8))
* **learn:** keep the consolidation flag per engine and record the S5b rerun ([d322159](https://github.com/erdilatifi/lumen/commit/d32215956f08cf86c63d5586441a0aa8bfec4182))
* **learn:** lower adapter training memory and record the first PM-4 run ([bc05295](https://github.com/erdilatifi/lumen/commit/bc05295cd98ca61bb82fbe9ae8f8114d11a0e516))
* **learn:** name parity-study variants by number ([e44adf4](https://github.com/erdilatifi/lumen/commit/e44adf45d6a94fa87b218352c9cf38fdacc72cbc))
* **learn:** quantise adapters block-wise to int8 so parity can hold ([9ac26e4](https://github.com/erdilatifi/lumen/commit/9ac26e46535ab5cc529ca0e675a614a51d6f01b3))
* **learn:** run training, export, quantisation and parity in separate processes ([6f4283c](https://github.com/erdilatifi/lumen/commit/6f4283c7747648113fc6a4d97f2f215d042bf02a))
* **learn:** ship the fp32 export when int8 misses parity on both gate sets ([df26eea](https://github.com/erdilatifi/lumen/commit/df26eeaa692002ed504df5485c95af45d7f37f76))
* **learnsim:** score each S7 adapter in a process separate from its training ([0ad3753](https://github.com/erdilatifi/lumen/commit/0ad37535e85eecbb5f470529fd2d2091e694367f))
* **learnsim:** train each S7 adapter in its own process to stay within the memory budget ([38f4834](https://github.com/erdilatifi/lumen/commit/38f4834a20b47711705a4e8bd4d5d1ba549a3f2f))
* **learn:** train adapters on the label posterior as design 6.3 states ([38e7311](https://github.com/erdilatifi/lumen/commit/38e731157899e3db1d4e0733a17d9d01a03012ba))
* **learn:** type the block-wise export settings ([7b0d4a2](https://github.com/erdilatifi/lumen/commit/7b0d4a29583210887b29f2ff02e23a4a9f963347))
* link release builds on macOS and report missing CA certificates instead of panicking ([7972dd3](https://github.com/erdilatifi/lumen/commit/7972dd35750c621020080e32ea5c1a6671ef907f))
* **models:** download safely from several processes and bound hash sizes ([2ec592f](https://github.com/erdilatifi/lumen/commit/2ec592fd481404c8dae81357f022c8a8eb75a886))
* **models:** find the entailment label when it is listed first in id2label ([1826312](https://github.com/erdilatifi/lumen/commit/1826312bf750fe49fc7462982ad2c6f84c90d5aa))
* **proxy:** persist the trace before the reply returns ([6438655](https://github.com/erdilatifi/lumen/commit/64386551b88d311a1c848931a7d0cd711dbe9cff))
* **proxy:** rename the not-found helper that clashed with the route handler ([2ab41f0](https://github.com/erdilatifi/lumen/commit/2ab41f0f3e31dd61fc58e9fabacd1119c766cbe1))
* **recipe:** keep the elite on ties and measure the cut's headroom ([b0f5c2b](https://github.com/erdilatifi/lumen/commit/b0f5c2ba7eff06375b8369e2515612b32cc8b26d))
* **review:** reject controls the shown evidence still supports and repeats of labelled claims ([09cfd9b](https://github.com/erdilatifi/lumen/commit/09cfd9b89a176070f59ecd4ce46b99c3e0cddecc))
* **sdk:** install the OTLP test dependency on Python 3.9 ([a32c49e](https://github.com/erdilatifi/lumen/commit/a32c49e3d252e130bffe0654da86f38cc2ddbd63))
* **sdk:** recover the sidecar after a failed, interrupted or forked call ([9af7293](https://github.com/erdilatifi/lumen/commit/9af7293e3b0206bfcb7518617bb86f518d3c152d))
* **sdk:** require Python 3.10 for the deepeval extra ([4ac8f31](https://github.com/erdilatifi/lumen/commit/4ac8f31114ff310f7dd94b52b87e7ddd6f9de611))
* **sdk:** require Python 3.10 for the llamaindex extra ([c1b068b](https://github.com/erdilatifi/lumen/commit/c1b068b70f946d4115a166dd5658213bda5cd758))
* second review pass over data sharing, hostile input and config errors ([03e35e7](https://github.com/erdilatifi/lumen/commit/03e35e75da49b78030cb67d0cd6446e4e3d12dce))
* **server:** close the database when the proxy shuts down ([bc49245](https://github.com/erdilatifi/lumen/commit/bc49245aae9cef89d039368460adc32a6ff48f48))
* **server:** finish claim capture review items ([d38d4fd](https://github.com/erdilatifi/lumen/commit/d38d4fdae68db24497dc9ab79d46a2d75a54142a))
* **server:** refuse unknown models and zero proxy limits, accept any bearer case ([3252497](https://github.com/erdilatifi/lumen/commit/3252497c2cb66e9fb69e125a7c2569da8f4c819d))
* **server:** shut the proxy down cleanly before its database is removed ([2daf7c3](https://github.com/erdilatifi/lumen/commit/2daf7c3878cd983ff7ce6870cd3087c53905a63c))
* **shadow:** offer flips beyond the review scan window first and stop re-hashing a candidate that failed to load ([73a0de2](https://github.com/erdilatifi/lumen/commit/73a0de2dbd7ad6e97fbfa49db820a9c93c8fdd02))
* **share:** block unconfirmed model text, agree on eval sets, stop double packaging, withdraw in the UI ([edf2ac4](https://github.com/erdilatifi/lumen/commit/edf2ac41155a97b01af4f4cd559a828983465a29))
* **stats:** iterate band controls without an index ([a924cfb](https://github.com/erdilatifi/lumen/commit/a924cfb71f1fe5cac2a1a06c91a4a6832aa8a5ec))
* **store,server:** lease running jobs and index builds, refuse cross-collection overwrites ([88838e0](https://github.com/erdilatifi/lumen/commit/88838e0a8d9f62ec473dd6d76f53be24676df645))
* **store:** compare recipe proposals, wait on a spent holdout, roll back to the replaced recipe ([af8c634](https://github.com/erdilatifi/lumen/commit/af8c634531bb567d7a88c69e654caca2eab2d624))
* **store:** share one data directory between processes safely ([adc6fff](https://github.com/erdilatifi/lumen/commit/adc6fffd811cf43a3d71046afb9263fb42c5d4a9))
* **tiers:** fail on a missing binary only when LUMEN_BIN names it ([3488a5b](https://github.com/erdilatifi/lumen/commit/3488a5b26e5d8daa33862da2db42176e18216c3e))
* **tiers:** strengthen HT0, harden the nvidia-smi query, pin rehearsal_cap ([6009732](https://github.com/erdilatifi/lumen/commit/600973204d18a833c41dfe3b476bffca3c92d71b))
* **trainmcp:** confine uploads and downloads, cap Lightning runtime, record the colab-mcp advisory decision ([06479cd](https://github.com/erdilatifi/lumen/commit/06479cdd7956ec777778ea8a498bd93a32ca68d6))
* **verify:** bring the release risk under the 0.05 cap with margin 0.36 ([717eb3e](https://github.com/erdilatifi/lumen/commit/717eb3ebd8400f320e620146638c85f75f6fad8b))
* **verify:** NLI uncertain margin 0.35, capping supported-release risk at 5% on the fit split ([ab25b74](https://github.com/erdilatifi/lumen/commit/ab25b74c82547b0f5eae08d778eeab3cf1b2e443))
* **verify:** raise the NLI uncertain margin to 0.36 to keep release risk under 5% ([dfc3a37](https://github.com/erdilatifi/lumen/commit/dfc3a37e64af9d9337628ce17810c96034cb922e))
* **verify:** read the whole document only when no sentence is close to the claim ([47760a5](https://github.com/erdilatifi/lumen/commit/47760a509a5a550230c445d2aa533b4d5d746234))
* **web:** drop stale selections, surface silent failures and remove unused code ([c52578e](https://github.com/erdilatifi/lumen/commit/c52578e0edd78f1378d349afca8c67ff82c011f4))
* **web:** drop the Observatory's chosen index and experiment with their collection ([7940fb1](https://github.com/erdilatifi/lumen/commit/7940fb161a56dd21733a144019dc0cb512c43ae5))
* **web:** keep ingest and index state with the collection that produced it ([a8d8584](https://github.com/erdilatifi/lumen/commit/a8d8584093cbf852cea3a2f533d924ce9498aa74))
* **web:** keep Lab choices and picked spans with their collection and test set ([6cc0e88](https://github.com/erdilatifi/lumen/commit/6cc0e88432c798c265865e535330da7ddf21bd90))


### Performance Improvements

* **verify:** faster sentence checks without batch-dependent scores (M54) ([dada263](https://github.com/erdilatifi/lumen/commit/dada2633af00f813a571bc8fd8bdc4a6c252c16b))
* **verify:** score one pair per model run and only the pairs a sentence needs ([7693536](https://github.com/erdilatifi/lumen/commit/7693536743e62bc4e1eb3c7a1fd7766f49892c1a))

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
