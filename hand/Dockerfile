FROM alpine:3
RUN apk add --no-cache chromium xvfb x11vnc novnc websockify python3 py3-websocket-client font-dejavu font-noto-emoji tini
COPY hand.py /hand.py
ENV HOME=/tmp PYTHONDONTWRITEBYTECODE=1 PYTHONUNBUFFERED=1
EXPOSE 3132 3133
ENTRYPOINT ["/sbin/tini", "-g", "--"]
CMD ["python3", "/hand.py"]
