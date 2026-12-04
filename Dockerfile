# syntax=docker/dockerfile:1
# Two images from one file:
#   docker build --target api -t periodic-lab-api .   Rust API (axum + sqlx), seeds itself on first start
#   docker build --target web -t periodic-lab-web .   nginx serving the SvelteKit build and proxying /api to the API
# `docker compose up --build` builds and wires both.

# ---------- API ----------
FROM rust:1-bookworm AS api-build
WORKDIR /src
# cache dependencies separately from our own code
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release && rm -rf src
COPY migrations ./migrations
# embedded in the binary at compile time
COPY data/pubchem_periodic_table.csv ./data/pubchem_periodic_table.csv
COPY src ./src
RUN touch src/main.rs && cargo build --release

FROM debian:bookworm-slim AS api
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /app app && mkdir -p /app/db && chown app /app/db
WORKDIR /app
COPY --from=api-build /src/target/release/periodic-lab /usr/local/bin/periodic-lab
# bundled data the API loads at startup (elements CSV, descriptions, isotopes, crystals, generated 3D models)
COPY data ./data
USER app
ENV BIND_ADDR=0.0.0.0:3000 \
    DATABASE_URL=sqlite:///app/db/periodic-lab.db?mode=rwc
EXPOSE 3000
VOLUME /app/db
ENTRYPOINT ["periodic-lab"]

# ---------- Web ----------
FROM node:24-alpine AS web-build
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web ./
RUN npm run build

FROM nginx:1.27-alpine AS web
COPY docker/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=web-build /web/build /usr/share/nginx/html
EXPOSE 80
