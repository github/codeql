const cp = require("child_process");
const http = require("http");

http.createServer((req, res) => {
  const input = req.url; // $ MISSING: Source
  const command = "ls " + input;

  cp.spawn("/usr/bin/env", ["sh", "-c", command]); // $ MISSING: Alert
  cp.execFile("env", ["bash", "-c", command]); // $ MISSING: Alert
  cp.spawn("nice", ["sh", "-c", command]); // $ MISSING: Alert
  cp.spawnSync("/usr/bin/nice", ["-n", "5", "/bin/bash", "-c", command]); // $ MISSING: Alert
  cp.execFileSync("/bin/env", ["-i", "-u", "OLD", "FOO=bar", "sh", "-c", command]); // $ MISSING: Alert
  cp.spawn("env", ["--", "FOO=bar", "sh", "-c", command]); // $ MISSING: Alert
  cp.spawn("env", ["--unset=FOO", "sh", "-c", command]); // $ MISSING: Alert
  cp.spawn("nice", ["--adjustment=5", "--", "sh", "-c", command]); // $ MISSING: Alert
  const shell = "sh";
  const args = [shell, "-c", command]; // $ MISSING: Sink
  cp.spawn("env", args); // $ MISSING: Alert
  runWithLauncher(["sh", "-c", command]); // $ MISSING: Sink

  cp.spawn("env", ["echo", "sh", "-c", command]);
  cp.spawn("env", ["echo"].concat(["sh", "-c", command]));
  cp.spawn("nice", ["echo", "sh", "-c", command]);
  cp.spawn("env", ["-u", "sh", "-c", command]);
  cp.spawn("env", ["sh", "-c", "echo safe", input]);
  cp.spawn("env", ["sh", input, "-c", "echo safe"]);
  cp.spawn("env", ["FOO=" + input, "sh", "-c", "echo safe"]);
  cp.spawn("other", ["sh", "-c", command]);
  cp.spawn("env", ["sh", "-c", ...[command]]);

  const overwritten = ["sh", "-c", command];
  overwritten[0] = "echo";
  cp.spawn("env", overwritten);

  const overwrittenCommand = ["sh", "-c", command];
  overwrittenCommand[2] = "echo safe";
  cp.spawn("env", overwrittenCommand);

  const shifted = ["sh", "-c", command];
  shifted.unshift("echo");
  cp.spawn("env", shifted);

  const laterChange = ["sh", "-c", command]; // $ MISSING: Sink
  cp.spawn("env", laterChange); // $ MISSING: Alert
  laterChange[0] = "echo";

  const conditional = ["sh", "-c", command]; // $ MISSING: Sink
  if (input) conditional[0] = "echo";
  cp.spawn("env", conditional); // $ MISSING: Alert
});

function runWithLauncher(args) {
  cp.spawn("env", args); // $ MISSING: Alert
}

http.createServer((req, res) => {
  const command = "ls " + req.url; // $ MISSING: Source
  const end = "--";
  cp.spawn("env", [end, "PATH=" + process.env.PATH, "sh", "-c", command]); // $ MISSING: Alert

  const forwarded = ["sh", "-c", command]; // $ MISSING: Sink
  cp.spawn("env", identity(forwarded)); // $ MISSING: Alert

  const executable = "env";
  runWithExecutable(executable, ["bash", "-lc", command]); // $ MISSING: Sink
  runWithReplacedArgs(["sh", "-c", command]);

  const unrelatedProperty = ["sh", "-c", command]; // $ MISSING: Sink
  unrelatedProperty.foo = "value";
  delete unrelatedProperty.foo;
  cp.spawn("env", unrelatedProperty); // $ MISSING: Alert
});

function runWithExecutable(executable, args) {
  const forwarded = args;
  cp.spawn(executable, forwarded); // $ MISSING: Alert
}

function runWithReplacedArgs(args) {
  args = ["echo"];
  cp.spawn("env", args);
}

function identity(value) {
  return value;
}
