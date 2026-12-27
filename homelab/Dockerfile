FROM python:3.12-slim

RUN apt-get update && apt-get install -y --no-install-recommends zstd ca-certificates && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt

COPY server.py .
COPY static/ ./static/

ENV DATA_DIR=/data
ENV HOST=0.0.0.0
ENV PORT=8765
ENV MAX_SNAPSHOTS_PER_GAME=20

VOLUME ["/data"]
EXPOSE 8765

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
  CMD python3 -c "import urllib.request; urllib.request.urlopen('http://127.0.0.1:8765/api/health', timeout=3)"

CMD ["uvicorn", "server:app", "--host", "0.0.0.0", "--port", "8765"]
