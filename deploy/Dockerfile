FROM rust:1-slim AS build
WORKDIR /src
COPY . .
# Commit shown in the web interface (set by CI; empty for local builds).
ARG GIT_SHA=""
ENV OSYNCED_GIT_SHA=$GIT_SHA
RUN cargo build --locked --release -p osynced-server

FROM debian:stable-slim
COPY --from=build /src/target/release/osynced-server /usr/local/bin/osynced-server
ENV OSYNCED_DATA=/data OSYNCED_LISTEN=0.0.0.0:8787
VOLUME /data
EXPOSE 8787
USER 1000:1000
ENTRYPOINT ["osynced-server"]
CMD ["serve"]
