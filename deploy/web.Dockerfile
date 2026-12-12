# syntax=docker/dockerfile:1
#
# Imagen de la interfaz (Next.js). Contexto: la raíz del repositorio.
# `API_URL` se hornea al construir: Next resuelve `rewrites()` en el build y guarda el destino.

FROM node:24-slim AS base
ENV PNPM_HOME=/pnpm
ENV PATH=$PNPM_HOME:$PATH
RUN npm install -g pnpm@11.22.0
WORKDIR /app

FROM base AS build
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY web ./
ARG API_URL
ENV API_URL=${API_URL}
ENV NEXT_TELEMETRY_DISABLED=1
RUN pnpm build

FROM build AS runtime
ENV NODE_ENV=production
ENV NEXT_TELEMETRY_DISABLED=1
# Next reescribe su caché de prerender mientras sirve: sin permiso, cada petición deja un `EACCES`.
RUN chown -R node:node .next
USER node
EXPOSE 8081
CMD ["sh", "-c", "node_modules/.bin/next start --hostname 0.0.0.0 --port ${PORT:-8081}"]
