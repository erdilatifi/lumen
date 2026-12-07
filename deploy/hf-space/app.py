import gradio as gr

from lumen_verify import check

PASSAGES = "The server keeps traces for 30 days. Backups run every night."
ANSWER = "Traces are kept for 30 days. Traces are encrypted with AES-256."


def run(passages: str, answer: str) -> list[list[str]]:
    blocks = [block.strip() for block in passages.split("\n\n") if block.strip()]
    if not blocks or not answer.strip():
        raise gr.Error("Give at least one passage and an answer.")
    report = check(answer, blocks)
    return [
        [
            sentence["text"],
            sentence["verdict"],
            " | ".join(evidence["quote"] for evidence in sentence["evidence"]),
        ]
        for sentence in report["sentences"]
    ]


demo = gr.Interface(
    fn=run,
    inputs=[
        gr.Textbox(label="Passages (blank line between passages)", lines=8, max_length=6000),
        gr.Textbox(label="Answer to check", lines=4, max_length=2000),
    ],
    outputs=gr.Dataframe(headers=["Sentence", "Verdict", "Evidence"], wrap=True),
    title="lumen-verify",
    description="Checks each sentence of an answer against the passages. The verifier makes mistakes; "
    "do not paste private text into a public demo.",
    examples=[[PASSAGES, ANSWER]],
    cache_examples=False,
    flagging_mode="never",
)

if __name__ == "__main__":
    demo.queue(default_concurrency_limit=1, max_size=16).launch()
