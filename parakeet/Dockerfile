# Build context: the repository root.
ARG BUILD_FROM=python:3.13-slim-bookworm

FROM python:3.13-slim-bookworm AS build
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*
RUN python -m venv /venv
COPY parakeet/requirements.txt /tmp/requirements.txt
RUN /venv/bin/pip install --no-cache-dir -r /tmp/requirements.txt
# Parakeet TDT 0.6B v3 int8 export (CC BY 4.0), baked in so the add-on runs offline.
RUN mkdir -p /models \
    && for f in encoder.int8.onnx decoder.int8.onnx joiner.int8.onnx tokens.txt; do \
         curl -fsSL "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/main/$f" -o "/models/$f"; \
       done

FROM $BUILD_FROM
ENV PATH="/venv/bin:$PATH" PYTHONUNBUFFERED=1
COPY --from=build /venv /venv
COPY --from=build /models /models
COPY parakeet/server.py /server.py
COPY parakeet/run.sh /run.sh
RUN chmod a+x /run.sh
LABEL org.opencontainers.image.source="https://github.com/tokigen/toki-tts" \
      org.opencontainers.image.description="NVIDIA Parakeet TDT 0.6B v3 speech to text for Home Assistant (Wyoming)" \
      org.opencontainers.image.licenses="CC-BY-4.0"
CMD ["/run.sh"]
