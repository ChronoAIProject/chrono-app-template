FROM node:24-alpine AS build
WORKDIR /app/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY locales.json /app/locales.json
COPY docs/quickstart*.md docs/identity*.md docs/architecture*.md docs/deployment*.md /app/docs/
COPY web/ ./
ARG SOURCE_REPOSITORY
ARG TEMPLATE_REPOSITORY
# Public ingestion keys only. Never pass a personal API token to Vite.
ARG VITE_ANALYTICS_ENV
ARG VITE_POSTHOG_REGION
ARG VITE_POSTHOG_QA_KEY
ARG VITE_POSTHOG_QA_ORIGIN
ARG VITE_POSTHOG_PRODUCTION_KEY
ARG VITE_POSTHOG_PRODUCTION_ORIGIN
RUN npm run build && chmod -R a=rX dist

FROM nginxinc/nginx-unprivileged:stable-alpine
COPY --chmod=0444 web/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /app/web/dist/ /usr/share/nginx/html/
USER 101:101
EXPOSE 8080
# chrono-cd names the Deployment and Service alike. The Pod name adds a
# ReplicaSet hash and a random suffix. Each fresh connection can reach a new Pod.
ENTRYPOINT ["sh", "-ec", "\
  : > /tmp/rollout-service.conf; \
  pod=$(hostname); \
  if [ -n \"$KUBERNETES_SERVICE_HOST\" ] && \
     printf '%s\\n' \"$pod\" | grep -Eq '^[a-z0-9]([a-z0-9-]{0,34}[a-z0-9])?-web-[a-z0-9]{1,10}-[a-z0-9]{5}$'; then \
    service=${pod%-*}; service=${service%-*}; \
    if hosts=$(timeout 2 getent hosts \"$service\"); then \
      ip=${hosts%%[[:space:]]*}; \
      case \"$ip\" in *:*) ip=\"[$ip]\" ;; esac; \
      for i in 1 2 3 4; do \
        printf 'server %s:8080 max_fails=0;\\n' \"$ip\"; \
      done > /tmp/rollout-service.conf; \
    fi; \
  fi; \
  exec nginx -g 'daemon off;'"]
