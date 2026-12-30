import http from "http";
import url from "url";
import otel, {
  diag,
  DiagConsoleLogger,
  logs as apiLogs,
  type DiagLogger,
  type Logger as ApiLogger,
} from "@opentelemetry/api";
import {
  createNoopLogger,
  logs as apiLogsPkg,
  type Logger as ApiLogsLogger,
} from "@opentelemetry/api-logs";
import { LoggerProvider } from "@opentelemetry/sdk-logs";

function logTyped(
  apiLogsLogger: ApiLogsLogger,
  apiLogger: ApiLogger,
  diagLogger: DiagLogger,
  username: unknown
) {
  apiLogsLogger.emit({ body: username }); // $ Alert
  apiLogger.emit({ body: username }); // $ Alert
  diagLogger.info("User:", username); // $ Alert
}

http.createServer((req, res) => {
  const q = url.parse(req.url!, true); // $ Source
  const username = q.query.username;

  const logger = apiLogsPkg.getLogger("http-server");
  logger.emit({ body: username }); // $ Alert
  logger.emit({ body: `User: ${username}` }); // $ Alert

  const providerLogger = apiLogsPkg.getLoggerProvider().getLogger("http-provider");
  providerLogger.emit({ body: username }); // $ Alert

  apiLogs.getLogger("core-api").emit({ body: username }); // $ Alert
  otel.logs.getLogger("default-import").emit({ body: username }); // $ Alert
  new LoggerProvider().getLogger("sdk-logs").emit({ body: username }); // $ Alert

  diag.info(`User: ${username}`); // $ Alert
  diag.error("Failed for user:", username); // $ Alert
  diag.createComponentLogger({ namespace: "http" }).warn(username); // $ Alert
  new DiagConsoleLogger().debug(username); // $ Alert

  logTyped(logger, apiLogs.getLogger("typed"), diag, username);

  // Safe cases
  const safeUsername = String(username).replace(/\n|\r/g, "");
  logger.emit({ body: safeUsername });
  logger.emit({ body: "login", attributes: { "user.name": username } });
  diag.info(safeUsername);
  createNoopLogger().emit({ body: username });

  res.end("ok");
});

const express = require("express");
express().get("/request", (req, res) => {
  const logger = apiLogsPkg.getLogger("express");
  logger.emit({ body: "request", attributes: req.query });
  res.end("ok");
});
