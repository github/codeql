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
  type LoggerProvider as ApiLogsLoggerProvider,
} from "@opentelemetry/api-logs";
import { LoggerProvider } from "@opentelemetry/sdk-logs";

declare function hash(value: unknown): string;
declare function require(id: string): any;

function testApiLogs(password: unknown, value: unknown) {
  const logger = apiLogsPkg.getLogger("auth-service");
  logger.emit({ body: password }); // $ Alert[js/clear-text-logging]
  logger.emit({ body: `Password is ${password}` }); // $ Alert[js/clear-text-logging]
  logger.emit({ body: { secret: password } }); // $ Alert[js/clear-text-logging]
  logger.emit({
    body: "login failed",
    attributes: { "user.password": value }, // $ Alert[js/clear-text-logging]
  });
  logger.emit({
    body: "startup",
    attributes: process.env, // $ Alert[js/clear-text-logging]
  });
  logger.emit({
    body: "auth error",
    exception: password, // $ Alert[js/clear-text-logging]
  });

  const record = { body: password }; // $ Alert[js/clear-text-logging]
  logger.emit(record);

  const attrs: Record<string, unknown> = {};
  attrs.token = password; // $ Source[js/clear-text-logging]
  logger.emit({ body: "auth", attributes: attrs }); // $ Alert[js/clear-text-logging]

  const providerLogger = apiLogsPkg.getLoggerProvider().getLogger("auth-provider");
  providerLogger.emit({ body: password }); // $ Alert[js/clear-text-logging]

  // Safe cases
  logger.emit({ body: "user signed in", severityText: "INFO" });
  logger.emit({ body: String(password).replace(/./g, "*") });
  logger.emit({
    body: "startup",
    attributes: { path: process.env.PATH, hashed: hash(password) },
  });

  // No-op logger drops records
  createNoopLogger().emit({ body: password });
}

function testCoreApiAndSdkLogs(password: unknown) {
  const logger = apiLogs.getLogger("core-api");
  logger.emit({ body: password }); // $ Alert[js/clear-text-logging]

  const defaultLogger = otel.logs.getLogger("default-import");
  defaultLogger.emit({ body: password }); // $ Alert[js/clear-text-logging]

  const sdkProvider = new LoggerProvider();
  const sdkLogger = sdkProvider.getLogger("sdk-logs");
  sdkLogger.emit({
    body: "auth failed",
    attributes: { secret: password }, // $ Alert[js/clear-text-logging]
  });
}

function testTypedLoggers(
  apiLogsLogger: ApiLogsLogger,
  apiLogsProvider: ApiLogsLoggerProvider,
  apiLogger: ApiLogger,
  diagLogger: DiagLogger,
  password: unknown
) {
  apiLogsLogger.emit({ body: password }); // $ Alert[js/clear-text-logging]
  apiLogsProvider.getLogger("typed-provider").emit({ body: password }); // $ Alert[js/clear-text-logging]
  apiLogger.emit({ body: password }); // $ Alert[js/clear-text-logging]
  diagLogger.error("auth failed", password); // $ Alert[js/clear-text-logging]
}

function testDiagLogging(password: unknown) {
  diag.info(password); // $ Alert[js/clear-text-logging]
  diag.error("auth failed:", password); // $ Alert[js/clear-text-logging]
  diag.warn(process.env); // $ Alert[js/clear-text-logging]

  const componentLogger = diag.createComponentLogger({ namespace: "auth" });
  componentLogger.debug(password); // $ Alert[js/clear-text-logging]
  componentLogger.verbose("secret:", password); // $ Alert[js/clear-text-logging]

  const consoleLogger = new DiagConsoleLogger();
  consoleLogger.warn(password); // $ Alert[js/clear-text-logging]

  // Safe cases
  diag.info("started", process.env.PATH);
  diag.debug(String(password).replace(/./g, "*"));
}

function emitHelper(record: unknown) {
  apiLogsPkg.getLogger("helper").emit(record as any);
}

function testInterproceduralEmit(password: unknown) {
  emitHelper({ body: password }); // $ Alert[js/clear-text-logging]
  emitHelper({ body: "auth", attributes: { secret: password } }); // $ Alert[js/clear-text-logging]
}

function testCommonJsRequire(password: unknown) {
  const { logs } = require("@opentelemetry/api-logs");
  logs.getLogger("cjs").emit({ body: password }); // $ Alert[js/clear-text-logging]
}

export {
  testApiLogs,
  testCoreApiAndSdkLogs,
  testTypedLoggers,
  testDiagLogging,
  testInterproceduralEmit,
  testCommonJsRequire,
};
