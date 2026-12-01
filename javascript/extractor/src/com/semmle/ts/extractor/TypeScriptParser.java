package com.semmle.ts.extractor;

import java.io.BufferedReader;
import java.io.BufferedWriter;
import java.io.Closeable;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.io.OutputStreamWriter;
import java.lang.ProcessBuilder.Redirect;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.TimeUnit;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonParseException;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import com.semmle.js.extractor.DependencyInstallationResult;
import com.semmle.js.extractor.EnvironmentVariables;
import com.semmle.js.extractor.ExtractionMetrics;
import com.semmle.js.extractor.VirtualSourceRoot;
import com.semmle.js.parser.JSParser;
import com.semmle.js.parser.ParsedProject;
import com.semmle.js.parser.JSParser.Result;
import com.semmle.util.data.StringUtil;
import com.semmle.util.exception.CatastrophicError;
import com.semmle.util.exception.Exceptions;
import com.semmle.util.exception.ResourceError;
import com.semmle.util.process.Env;

/**
 * The Java half of our wrapper for invoking the TypeScript parser.
 *
 * <p>The parser is the {@code typescript-parser-wrapper} mode of the Rust extractor binary, expected
 * at {@code $SEMMLE_DIST/tools/$CODEQL_PLATFORM/extractor}; non-standard locations can be
 * configured using the property {@value #PARSER_WRAPPER_PATH_ENV_VAR}.
 *
 * <p>The parser is started upon parsing the first TypeScript file and then is kept running in the
 * background, passing it requests for parsing files and getting JSON-encoded ASTs as responses.
 */
public class TypeScriptParser {
  /**
   * An environment variable that can be set to indicate the location of the TypeScript parser
   * (the Rust extractor binary) when running without SEMMLE_DIST.
   */
  public static final String PARSER_WRAPPER_PATH_ENV_VAR = "SEMMLE_TYPESCRIPT_PARSER_WRAPPER";

  /**
   * Exit code of a process killed by <code>SIGABRT</code>, which is how the parser exits when it
   * runs out of memory.
   */
  private static final int EXIT_CODE_SIG_ABORT = 128 + 6;

  /**
   * Exit code of an aborted process on Windows (<code>STATUS_STACK_BUFFER_OVERRUN</code>, from
   * the <code>__fastfail</code> that Rust aborts with), the equivalent of {@link
   * #EXIT_CODE_SIG_ABORT}.
   */
  private static final int EXIT_CODE_WINDOWS_ABORT = 0xC0000409;

  /** The parser wrapper process, if it has been started already. */
  private Process parserWrapperProcess;

  private String parserWrapperCommand;

  /** Streams for communicating with the parser wrapper process. */
  private BufferedWriter toParserWrapper;

  private BufferedReader fromParserWrapper;

  /** Metadata requested immediately after starting the TypeScript parser. */
  private TypeScriptParserMetadata metadata;

  /** Verifies that the TypeScript parser can be found and throws an exception otherwise. */
  public void verifyInstallation() {
    getParserWrapper();
  }

  /** Start the parser wrapper process. */
  private void setupParserWrapper() {
    List<String> cmd = new ArrayList<>();
    cmd.add(getParserWrapper().getAbsolutePath());
    cmd.add("typescript-parser-wrapper");

    ProcessBuilder pb = new ProcessBuilder(cmd);
    parserWrapperCommand = StringUtil.glue(" ", cmd);

    try {
      pb.redirectError(Redirect.INHERIT); // Forward stderr to our own stderr.
      parserWrapperProcess = pb.start();
      OutputStream os = parserWrapperProcess.getOutputStream();
      OutputStreamWriter osw = new OutputStreamWriter(os, "UTF-8");
      toParserWrapper = new BufferedWriter(osw);
      InputStream is = parserWrapperProcess.getInputStream();
      InputStreamReader isr = new InputStreamReader(is, "UTF-8");
      fromParserWrapper = new BufferedReader(isr);
      this.loadMetadata();
    } catch (IOException e) {
      throw new CatastrophicError(
          "Could not start TypeScript parser wrapper " + "(command: ." + parserWrapperCommand + ")",
          e);
    }
  }

  /** Get the location of the parser wrapper executable. */
  private File getParserWrapper() {
    File parserWrapper;
    String explicitPath = Env.systemEnv().get(PARSER_WRAPPER_PATH_ENV_VAR);
    if (explicitPath != null) {
      parserWrapper = new File(explicitPath);
    } else {
      parserWrapper =
          new File(
              EnvironmentVariables.getExtractorRoot(),
              "tools/" + getPlatform() + "/extractor" + (isWindows() ? ".exe" : ""));
    }
    if (!parserWrapper.isFile())
      throw new ResourceError(
          "Could not find TypeScript parser: " + parserWrapper + " does not exist.");
    return parserWrapper;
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

  /**
   * Send a {@code request} to the parser wrapper process, and return the response it
   * replies with.
   */
  private JsonObject talkToParserWrapper(JsonObject request) {
    if (parserWrapperProcess == null) setupParserWrapper();

    if (!parserWrapperProcess.isAlive()) {
      throw getExceptionFromMalformedResponse(null, null);
    }

    String response = null;
    try {
      toParserWrapper.write(request.toString());
      toParserWrapper.newLine();
      toParserWrapper.flush();
      response = fromParserWrapper.readLine();
      if (response == null || response.isEmpty()) {
        throw getExceptionFromMalformedResponse(response, null);
      }
      try {
        return new JsonParser().parse(response).getAsJsonObject();
      } catch (JsonParseException | IllegalStateException e) {
        throw getExceptionFromMalformedResponse(response, e);
      }
    } catch (IOException e) {
      throw new CatastrophicError(
          "Could not communicate with TypeScript parser wrapper "
              + "(command: ."
              + parserWrapperCommand
              + ").",
          e);
    }
  }

  /**
   * Creates an exception object describing the best known reason for the TypeScript parser wrapper
   * failing to behave as expected.
   *
   * Note that the stderr stream is redirected to our stderr so a more descriptive error is likely
   * to be found in the log, but we try to make the Java exception descriptive as well.
   */
  private RuntimeException getExceptionFromMalformedResponse(String response, Exception e) {
    try {
      Integer exitCode = null;
      if (parserWrapperProcess.waitFor(1L, TimeUnit.SECONDS)) {
        exitCode = parserWrapperProcess.waitFor();
      }
      if (exitCode != null && (exitCode == EXIT_CODE_SIG_ABORT || exitCode == EXIT_CODE_WINDOWS_ABORT)) {
        // this is caught in the auto-builder, and handled as an OOM. Check there if the message is changed.
        return new TypeScriptWrapperOOMError("The TypeScript parser wrapper crashed, possibly from running out of memory.", e);
      }
      if (exitCode != null) {
        return new CatastrophicError("The TypeScript parser wrapper crashed with exit code " + exitCode);
      }
    } catch (InterruptedException e1) {
      Exceptions.ignore(e, "This is for diagnostic purposes only.");
    }
    if (response == null) {
      return new CatastrophicError("No response from TypeScript parser wrapper", e);
    }
    return new CatastrophicError("Unexpected response from TypeScript parser wrapper:\n" + response, e);
  }

  /**
   * Requests metadata from the TypeScript process. See {@link TypeScriptParserMetadata}.
   */
  private void loadMetadata() {
    JsonObject request = new JsonObject();
    request.add("command", new JsonPrimitive("get-metadata"));
    JsonObject response = talkToParserWrapper(request);
    checkResponseType(response, "metadata");
    this.metadata = new TypeScriptParserMetadata(response);
  }

  /**
   * Returns the AST for a given source file.
   *
   * <p>Type information will be available if the file is part of a currently open project, although
   * this is not yet implemented.
   *
   * <p>If the file is not part of a project, only syntactic information will be extracted.
   */
  public Result parse(File sourceFile, String source, ExtractionMetrics metrics) {
    JsonObject request = new JsonObject();
    request.add("command", new JsonPrimitive("parse"));
    request.add("filename", new JsonPrimitive(sourceFile.getAbsolutePath()));
    metrics.startPhase(ExtractionMetrics.ExtractionPhase.TypeScriptParser_talkToParserWrapper);
    JsonObject response = talkToParserWrapper(request);
    metrics.stopPhase(ExtractionMetrics.ExtractionPhase.TypeScriptParser_talkToParserWrapper);
    try {
      checkResponseType(response, "ast");
      JsonObject ast = response.get("ast").getAsJsonObject();
      metrics.startPhase(ExtractionMetrics.ExtractionPhase.TypeScriptASTConverter_convertAST);
      Result converted = new TypeScriptASTConverter(metadata).convertAST(ast, source);
      metrics.stopPhase(ExtractionMetrics.ExtractionPhase.TypeScriptASTConverter_convertAST);
      return converted;
    } catch (IllegalStateException e) {
      throw new CatastrophicError(
          "TypeScript parser wrapper sent unexpected response: " + response, e);
    }
  }

  /**
   * Informs the parser process that the following files are going to be requested, in that order.
   *
   * <p>The parser process uses this list to start work on the next file before it is requested.
   */
  public void prepareFiles(List<File> files) {
    JsonObject request = new JsonObject();
    request.add("command", new JsonPrimitive("prepare-files"));
    JsonArray filenames = new JsonArray();
    for (File file : files) {
      filenames.add(new JsonPrimitive(file.getAbsolutePath()));
    }
    request.add("filenames", filenames);
    JsonObject response = talkToParserWrapper(request);
    checkResponseType(response, "ok");
  }

  /**
   * Closes any open project, and in general, brings the TypeScript wrapper to a fresh state as if
   * it had just been restarted.
   *
   * <p>This is to ensure tests are isolated but without the cost of restarting the parser process.
   */
  public void reset() {
    try {
      resetInternal();
    } catch (CatastrophicError e) {
      Exceptions.ignore(e, "Restarting process instead");
      killProcess();
    }
  }

  private void resetInternal() {
    if (parserWrapperProcess == null) {
      return; // Ignore reset requests if the process is not running.
    }
    JsonObject request = new JsonObject();
    request.add("command", new JsonPrimitive("reset"));
    JsonObject response = talkToParserWrapper(request);
    try {
      checkResponseType(response, "reset-done");
    } catch (IllegalStateException e) {
      throw new CatastrophicError(
          "TypeScript parser wrapper sent unexpected response: " + response, e);
    }
  }

  private void checkResponseType(JsonObject response, String type) {
    JsonElement typeElm = response.get("type");
    // Report unexpected response types as an internal error.
    if (typeElm == null || !typeElm.getAsString().equals(type)) {
      throw new CatastrophicError(
          "TypeScript parser sent unexpected response: " + response + ". Expected " + type);
    }
  }

  private void tryClose(Closeable stream) {
    if (stream == null) return;
    try {
      stream.close();
    } catch (IOException e) {
      Exceptions.ignore(e, "Closing stream");
    }
  }

  /**
   * Forcibly closes the parser process.
   *
   * <p>A new process will be started the next time a request is made.
   */
  public void killProcess() {
    if (parserWrapperProcess != null) {
      parserWrapperProcess.destroy();
      parserWrapperProcess = null;
    }
    tryClose(toParserWrapper);
    tryClose(fromParserWrapper);
    toParserWrapper = null;
    fromParserWrapper = null;
  }
}
