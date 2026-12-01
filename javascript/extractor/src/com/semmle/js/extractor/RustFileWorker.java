package com.semmle.js.extractor;

import com.google.gson.JsonObject;
import com.google.gson.JsonParseException;
import com.google.gson.JsonParser;
import com.semmle.js.extractor.FileExtractor.FileType;
import com.semmle.util.exception.ResourceError;
import com.semmle.util.process.Env;
import java.io.BufferedReader;
import java.io.BufferedWriter;
import java.io.File;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.lang.ProcessBuilder.Redirect;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.Locale;
import java.util.concurrent.ConcurrentLinkedQueue;

/**
 * Extracts whole files with the {@code file-worker} mode of the Rust extractor binary at {@code
 * tools/$CODEQL_PLATFORM/extractor}, which writes their TRAP files and source archive entries like
 * {@link FileExtractor} does, to the locations given by the environment.
 *
 * <p>Worker processes are started on demand and reused; each handles one file at a time, so there
 * are at most as many as files extracted concurrently.
 */
public class RustFileWorker {
  /** An exception in the Rust extractor; its string form is that of the Java exception. */
  public static class ExtractionException extends RuntimeException {
    private static final long serialVersionUID = 1L;

    public ExtractionException(String javaException) {
      super(javaException);
    }

    @Override
    public String toString() {
      return getMessage();
    }
  }

  private static final ConcurrentLinkedQueue<Worker> idleWorkers = new ConcurrentLinkedQueue<>();

  /**
   * Extracts {@code file}, read with the default encoding of {@code config}.
   *
   * @return the result, or {@code null} if the worker cannot handle the file (for example because
   *     of its encoding) and wrote nothing, so that it must be extracted in Java
   */
  public static ParseResultInfo extract(File file, FileType type, ExtractorConfig config)
      throws IOException {
    JsonObject request = new JsonObject();
    request.addProperty("file", file.getAbsolutePath());
    request.addProperty("fileType", type.toString());
    request.addProperty("defaultEncoding", config.getDefaultEncoding());

    Worker worker = idleWorkers.poll();
    if (worker == null) worker = new Worker();
    JsonObject response;
    try {
      response = worker.talk(request);
    } catch (IOException | JsonParseException | IllegalStateException e) {
      worker.process.destroy();
      throw new IOException("Could not communicate with the Rust extractor.", e);
    }
    idleWorkers.add(worker);

    String status = response.get("status").getAsString();
    switch (status) {
      case "ok":
        return new ParseResultInfo(
            response.get("linesOfCode").getAsInt(),
            response.get("linesOfComments").getAsInt(),
            Collections.emptyList());
      case "unsupported":
        return null;
      case "error":
        throw new ExtractionException(response.get("message").getAsString());
      default:
        throw new IOException("Unexpected response from the Rust extractor: " + response);
    }
  }

  private static class Worker {
    private final Process process;
    private final BufferedWriter toWorker;
    private final BufferedReader fromWorker;

    Worker() throws IOException {
      ProcessBuilder pb = new ProcessBuilder(getBinary().getAbsolutePath(), "file-worker");
      pb.redirectError(Redirect.INHERIT);
      process = pb.start();
      toWorker =
          new BufferedWriter(
              new OutputStreamWriter(process.getOutputStream(), StandardCharsets.UTF_8));
      fromWorker =
          new BufferedReader(new InputStreamReader(process.getInputStream(), StandardCharsets.UTF_8));
    }

    JsonObject talk(JsonObject request) throws IOException {
      toWorker.write(request.toString());
      toWorker.newLine();
      toWorker.flush();
      String response = fromWorker.readLine();
      if (response == null) throw new IOException("The Rust extractor exited unexpectedly.");
      return new JsonParser().parse(response).getAsJsonObject();
    }
  }

  private static File getBinary() {
    File binary =
        new File(
            EnvironmentVariables.getExtractorRoot(),
            "tools/" + getPlatform() + "/extractor" + (isWindows() ? ".exe" : ""));
    if (!binary.isFile())
      throw new ResourceError("Could not find the Rust extractor: " + binary + " does not exist.");
    return binary;
  }

  private static boolean isWindows() {
    return System.getProperty("os.name").toLowerCase(Locale.ROOT).startsWith("windows");
  }

  /**
   * Gets the CodeQL platform name, as set by the CodeQL CLI in <code>CODEQL_PLATFORM</code> or
   * derived from the operating system.
   */
  private static String getPlatform() {
    String platform = Env.systemEnv().getNonEmpty("CODEQL_PLATFORM");
    if (platform != null) return platform;
    if (isWindows()) return "win64";
    if (System.getProperty("os.name").toLowerCase(Locale.ROOT).startsWith("mac")) return "osx64";
    return "linux64";
  }
}
