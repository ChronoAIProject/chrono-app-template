FROM node:24-alpine
ENV NODE_ENV=production PORT=8080
WORKDIR /app/api
COPY api/package.json api/package-lock.json ./
RUN npm ci --omit=dev --no-audit --no-fund && npm cache clean --force
COPY api/src ./src
COPY app.config.json /app/app.config.json
USER 1000:1000
EXPOSE 8080
CMD ["node", "src/server.mjs"]
