# Labelling speed

Label type: constructed. The reviewer was an AI agent driving the `/certify` screen with the keyboard through the built-in browser; the timings include the agent's own reasoning time between key presses. These are AI labels, never human labels, and they are not used for any certificate.

Setup: `lumen certify init` at preset `certified` (seed 7) over 20 answers from the bake-off sample of the fit split, with 4 synthetic controls planted (control share 0.176), 24 items in the reviewer's order. The agent labelled the first 10 items and stopped.

| Items labelled | Total seconds | Mean s/item | Median s/item | Range s/item | Sentences flagged |
| --- | --- | --- | --- | --- | --- |
| 10 | 124.7 | 12.5 | 7.4 | 3.6–58.7 | 30 |

Source: `speed.labels.json` (the label file the screen saved, `lumen-certify-labels/1`, reviewer `claude-a`). A human reviewer reads the passages; their pace is an owner measurement.
