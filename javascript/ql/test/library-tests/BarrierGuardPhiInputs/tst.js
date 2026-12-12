function overwriteOnFailure() {
  let x = SOURCE("overwrite");
  if (!BARRIER(x)) {
    x = "safe";
  }
  SINK(x);
}

function explicitElse() {
  let x = SOURCE("else");
  if (BARRIER(x)) {
    use(x);
  } else {
    x = "safe";
  }
  SINK(x);
}

function preserveUnguardedInput() {
  let x = SOURCE("guarded");
  if (!BARRIER(x)) {
    x = SOURCE("fallback");
  }
  SINK(x); // $ flow=fallback
}

function reassignInsideGuardedBranch() {
  let x = SOURCE("guarded");
  if (BARRIER(x)) {
    x = SOURCE("reassigned");
  } else {
    x = "safe";
  }
  SINK(x); // $ flow=reassigned
}

function postGuardTransform() {
  let x = SOURCE("transform");
  if (!BARRIER(x)) {
    x = "safe";
  }
  x = x.trim();
  SINK(x);
}

function postGuardTransformUnguardedFallback() {
  let x = SOURCE("transform-guarded");
  if (!BARRIER(x)) {
    x = SOURCE("transform-fallback");
  }
  x = x.trim();
  SINK(x); // $ flow=transform-fallback
}

function compoundDisjunctiveGuards() {
  let x = SOURCE("compound-and-not");
  if (!BARRIER(x) && !BARRIER2(x)) {
    x = "safe";
  }
  SINK(x);

  let y = SOURCE("compound-or-else");
  if (BARRIER(y) || BARRIER2(y)) {
    use(y);
  } else {
    y = "safe";
  }
  SINK(y);
}

function compoundFalsyAndGuard() {
  let x = SOURCE("falsy-and");
  if (x && !BARRIER(x)) {
    x = "safe";
  }
  SINK(x);
}

function incompleteCompoundGuard() {
  let x = SOURCE("incomplete");
  if (something(x) || BARRIER(x)) {
    // not sanitized when `something(x)` is true
  } else {
    x = "safe";
  }
  SINK(x); // $ flow=incomplete
}

function reflectiveGuardCall() {
  let x = SOURCE("reflective-ok");
  if (!BARRIER.call(null, x)) {
    x = "safe";
  }
  SINK(x);

  let y = SOURCE("reflective-receiver");
  if (!BARRIER.call(y)) {
    y = "safe";
  }
  SINK(y); // $ flow=reflective-receiver
}

function loopGuard() {
  let x = SOURCE("loop");
  while (!BARRIER(x)) {
    x = nextCandidate();
  }
  SINK(x);
}

function returnOnFailure() {
  let x = SOURCE("return");
  if (!BARRIER(x)) {
    return;
  }
  SINK(x);
}

function capturedVariableStillFlows() {
  let x = SOURCE("captured");
  const read = () => x;
  read();
  SINK(x); // $ flow=captured
}

SINK(SOURCE("control")); // $ flow=control
