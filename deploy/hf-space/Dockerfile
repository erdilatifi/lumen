FROM python:3.13-slim-trixie
RUN useradd -m -u 1000 user
USER user
ENV PATH=/home/user/.local/bin:$PATH \
    LUMEN_MODELS_DIR=/home/user/models \
    GRADIO_SERVER_NAME=0.0.0.0 \
    GRADIO_SERVER_PORT=7860 \
    GRADIO_ANALYTICS_ENABLED=False
WORKDIR /home/user/app
COPY --chown=user requirements.txt .
RUN pip install --no-cache-dir --user -r requirements.txt
RUN python -m lumen_verify pull nli-deberta-v3-xsmall
COPY --chown=user app.py .
CMD ["python", "app.py"]
