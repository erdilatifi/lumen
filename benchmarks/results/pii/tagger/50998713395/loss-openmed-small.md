| only this part in int8 | nodes | phone_number 19-21 | phone_number 27-37 | labels changed | mean gap | largest |
|---|---|---|---|---|---|---|
| nothing (32-bit) | 0 | 0.8042 | - | 0 | 0 | 0 |
| everything | | 0.7917 | 0.8656 | 2 | 0.0040 | 0.0478 |
| embeddings | 1 | 0.7972 | - | 1 | 0.0038 | 0.0413 |
| all layers | 37 | 0.8081 | - | 0 | 0.0019 | 0.0389 |
| layer 0 | 6 | 0.8022 | - | 0 | 0.0008 | 0.0141 |
| every attention/self/query_proj | 6 | 0.8032 | - | 0 | 0.0004 | 0.0055 |
| every attention/self/key_proj | 6 | 0.8043 | - | 0 | 0.0007 | 0.0097 |
| every attention/self/value_proj | 6 | 0.8128 | - | 0 | 0.0019 | 0.0323 |
| every attention/output/dense | 6 | 0.8063 | - | 0 | 0.0005 | 0.0090 |
| every intermediate/dense | 6 | 0.8010 | - | 0 | 0.0009 | 0.0187 |
| every output/dense | 6 | 0.8031 | - | 0 | 0.0012 | 0.0153 |
| layer 1 | 6 | 0.7994 | - | 0 | 0.0006 | 0.0142 |
| layer 2 | 6 | 0.7998 | - | 0 | 0.0007 | 0.0146 |
| layer 3 | 6 | 0.8079 | - | 0 | 0.0015 | 0.0199 |
| layer 4 | 6 | 0.8050 | - | 0 | 0.0006 | 0.0142 |
| layer 5 | 6 | 0.8050 | - | 0 | 0.0005 | 0.0063 |
| outside the layers | 1 | 0.8059 | - | 0 | 0.0002 | 0.0044 |
| all layers, weights only | 37 | 0.8061 | - | 0 | 0.0011 | 0.0186 |
