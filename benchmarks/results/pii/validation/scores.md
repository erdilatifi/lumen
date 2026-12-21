| system | primary | G recall | G precision | TAB direct | TAB precision | trap FP/1000 | floor | p50 / p95 ms per 1000 chars | peak MB | model MB |
|---|---|---|---|---|---|---|---|---|---|---|
| gliner-multi-pii | 0.376 | 0.738 | 0.800 | 0.013 | 0.859 | 241.130 | yes | 1555.6 / 2870.8 | 2882.770 | 1155.900 |
| gliner-pii-base | 0.424 | 0.688 | 0.800 | 0.160 | 0.800 | 672.799 | yes | 700.8 / 1724.7 | 1846.523 | 664.141 |
| gliner-pii-edge | 0.604 | 0.747 | 0.801 | 0.462 | 0.801 | 452.694 | yes | 804.4 / 1130.7 | 1162.938 | 180.736 |
| gliner2-fastino | 0.883 | 0.869 | 0.800 | 0.896 | 0.801 | 538.765 | yes | 1322.7 / 2988.1 | 3070.828 | 1228.422 |
| lumen-main | 0.294 | 0.215 | 0.966 | 0.373 | 0.968 | 0.000 | yes | 0.2 / 0.2 | 181.430 | 0.000 |
| nvidia-gliner-pii | 0.741 | 0.878 | 0.800 | 0.605 | 0.811 | 594.612 | yes | 3542.3 / 8900.2 | 3961.930 | 1782.001 |
| openai-privacy-filter | 0.447 | 0.553 | 0.819 | 0.341 | 0.935 | 180.026 | yes | 1447.0 / 2220.3 | 4188.180 | 2798.989 |
| openmed-pii-small | 0.619 | 0.757 | 0.916 | 0.480 | 0.906 | 389.619 | yes | 273.1 / 636.6 | 1248.297 | 565.556 |
| presidio-lg | 0.356 | 0.264 | 0.908 | 0.448 | 0.814 | 128.121 | yes | 37.5 / 62.8 | 875.293 | 445.144 |
| presidio-sm | 0.346 | 0.274 | 0.841 | 0.419 | 0.819 | 159.001 | yes | 33.7 / 67.6 | 268.742 | 15.242 |

```json
{
  "precision_floor_reached_by": [
    "gliner-multi-pii",
    "gliner-pii-base",
    "gliner-pii-edge",
    "gliner2-fastino",
    "lumen-main",
    "nvidia-gliner-pii",
    "openai-privacy-filter",
    "openmed-pii-small",
    "presidio-lg",
    "presidio-sm"
  ],
  "best_rival": "gliner2-fastino",
  "lumen_minus_rival": {
    "gliner2-fastino": {
      "difference": -0.5891287185611191,
      "low": -0.6138665137435688,
      "high": -0.5651759523376966,
      "p": 1.0,
      "holm_p": 1.0
    },
    "nvidia-gliner-pii": {
      "difference": -0.44759432187562875,
      "low": -0.47395064652464275,
      "high": -0.4229794750655758,
      "p": 1.0,
      "holm_p": 1.0
    },
    "openmed-pii-small": {
      "difference": -0.3249410079575302,
      "low": -0.3449908801374004,
      "high": -0.30629032236174136,
      "p": 1.0,
      "holm_p": 1.0
    },
    "gliner-pii-edge": {
      "difference": -0.31044992041863967,
      "low": -0.33303131724182966,
      "high": -0.288575580021307,
      "p": 1.0,
      "holm_p": 1.0
    },
    "openai-privacy-filter": {
      "difference": -0.1531612040782453,
      "low": -0.17661542885934095,
      "high": -0.13050283229299883,
      "p": 1.0,
      "holm_p": 1.0
    },
    "gliner-pii-base": {
      "difference": -0.13021037894553486,
      "low": -0.16043389767945196,
      "high": -0.10159227077646152,
      "p": 1.0,
      "holm_p": 1.0
    },
    "gliner-multi-pii": {
      "difference": -0.08193419239845837,
      "low": -0.10255229587233324,
      "high": -0.06247975913960241,
      "p": 1.0,
      "holm_p": 1.0
    },
    "presidio-lg": {
      "difference": -0.06234014087601117,
      "low": -0.08466554450864436,
      "high": -0.04072336968825244,
      "p": 1.0,
      "holm_p": 1.0
    },
    "presidio-sm": {
      "difference": -0.05241082692060883,
      "low": -0.07507699941337231,
      "high": -0.030384213263925583,
      "p": 1.0,
      "holm_p": 1.0
    }
  },
  "lumen_main_floor_failures": [],
  "power": {
    "proxy_pair": [
      "gliner2-fastino",
      "nvidia-gliner-pii"
    ],
    "sizes": [
      1260,
      127
    ],
    "standard_error": 0.0204530189696895,
    "0.03": {
      "lower_bound_above_zero": 0.3259,
      "and_point_at_least_minimum": 0.3259
    },
    "0.04": {
      "lower_bound_above_zero": 0.5151,
      "and_point_at_least_minimum": 0.5151
    },
    "0.05": {
      "lower_bound_above_zero": 0.6984,
      "and_point_at_least_minimum": 0.6984
    }
  }
}
```
