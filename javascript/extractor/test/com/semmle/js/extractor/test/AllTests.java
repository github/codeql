package com.semmle.js.extractor.test;

import com.google.devtools.build.runfiles.Runfiles;
import com.semmle.util.process.Env;
import java.util.HashMap;
import java.util.Map;
import org.junit.BeforeClass;
import org.junit.runner.RunWith;
import org.junit.runners.Suite;
import org.junit.runners.Suite.SuiteClasses;

@RunWith(Suite.class)
@SuiteClasses({
  JSXTests.class,
  NodeJSDetectorTests.class,
  ES2015DetectorTests.class,
  TrapTests.class,
  ObjectRestSpreadTests.class,
  ClassPropertiesTests.class,
  FunctionSentTests.class,
  DecoratorTests.class,
  ExportExtensionsTests.class,
  AutoBuildTests.class,
  RobustnessTests.class,
  NumericSeparatorTests.class
})
public class AllTests {

  @BeforeClass
  public static void setUp() throws Exception {
    Runfiles.Preloaded runfiles = Runfiles.preload();
    String tsParser = runfiles.unmapped().rlocation(System.getenv("TS_PARSER"));
    Map<String, String> envUpdate = new HashMap<>();
    envUpdate.put("SEMMLE_TYPESCRIPT_PARSER_WRAPPER", tsParser);

    Env.systemEnv().pushEnvironmentContext(envUpdate);
  }
}
