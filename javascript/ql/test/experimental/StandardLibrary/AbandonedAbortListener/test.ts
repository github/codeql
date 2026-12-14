async function waitForAbort(signal: AbortSignal) {
  if (signal.aborted) return;
  await new Promise<void>((resolve) => {
    signal.addEventListener("abort", () => resolve(), { once: true });
  });
}

function waitForAbortWithHandler(signal: AbortSignal) {
  return new Promise<void>((resolve, reject) => {
    const onAbort = () => Promise.resolve().then(resolve, reject);
    if (signal.aborted) {
      onAbort();
    } else {
      signal.addEventListener("abort", onAbort, { once: true });
    }
  });
}

async function raceWithHelper(task: Promise<void>, signal: AbortSignal) {
  return Promise.race([
    task,
    waitForAbort(signal), // $ Alert
  ]);
}

async function raceWithChainedHelper(task: Promise<void>, signal: AbortSignal) {
  return Promise.race([
    task,
    waitForAbortWithHandler(signal).then(() => undefined), // $ Alert
  ]);
}

async function raceInline(task: Promise<void>, signal: AbortSignal) {
  if (signal.aborted) return;
  return Promise.race([
    task,
    new Promise<void>((resolve) => {
      signal.addEventListener("abort", () => resolve(), { once: true });
    }), // $ Alert
  ]);
}

async function raceWithAliasedWait(task: Promise<void>, signal: AbortSignal) {
  const aborted = waitForAbort(signal);
  return Promise.race([
    task,
    aborted, // $ Alert
  ]);
}

async function raceAndCleanUp(task: Promise<void>, signal: AbortSignal) {
  if (signal.aborted) return;
  let onAbort!: () => void;
  const aborted = new Promise<void>((resolve) => {
    onAbort = () => resolve();
    signal.addEventListener("abort", onAbort, { once: true });
  });
  try {
    await Promise.race([task, aborted]); // OK
  } finally {
    signal.removeEventListener("abort", onAbort);
  }
}

async function waitForBoth(task: Promise<void>, signal: AbortSignal) {
  return Promise.all([task, waitForAbort(signal)]); // OK
}

async function raceOne(signal: AbortSignal) {
  return Promise.race([waitForAbort(signal)]); // OK
}

async function raceWithSameSignalOption(task: Promise<void>, signal: AbortSignal) {
  if (signal.aborted) return;
  const aborted = new Promise<void>((resolve) => {
    signal.addEventListener("abort", () => resolve(), { once: true, signal });
  });
  await Promise.race([task, aborted]); // $ MISSING: Alert
}

async function raceWithUndefinedSignalOption(task: Promise<void>, signal: AbortSignal) {
  if (signal.aborted) return;
  const aborted = new Promise<void>((resolve) => {
    signal.addEventListener("abort", () => resolve(), { once: true, signal: undefined });
  });
  await Promise.race([task, aborted]); // $ MISSING: Alert
}

async function raceWithFulfillmentCleanup(task: Promise<void>, signal: AbortSignal) {
  if (signal.aborted) return;
  let onAbort!: () => void;
  const aborted = new Promise<void>((resolve) => {
    onAbort = () => resolve();
    signal.addEventListener("abort", onAbort, { once: true });
  });
  await Promise.race([task, aborted]); // $ MISSING: Alert
  signal.removeEventListener("abort", onAbort);
}

async function raceWithAbortOnlyCleanup(task: Promise<void>, signal: AbortSignal) {
  if (signal.aborted) return;
  const aborted = new Promise<void>((resolve) => {
    const onAbort = () => {
      signal.removeEventListener("abort", onAbort);
      resolve();
    };
    signal.addEventListener("abort", onAbort);
  });
  await Promise.race([task, aborted]); // $ MISSING: Alert
}

async function raceWithSignalCleanup(task: Promise<void>, signal: AbortSignal) {
  if (signal.aborted) return;
  const cleanup = new AbortController();
  const aborted = new Promise<void>((resolve) => {
    signal.addEventListener("abort", () => resolve(), { signal: cleanup.signal });
  });
  try {
    await Promise.race([task, aborted]); // OK
  } finally {
    cleanup.abort();
  }
}

async function raceWithPromiseFinally(task: Promise<void>, signal: AbortSignal) {
  if (signal.aborted) return;
  let onAbort!: () => void;
  const aborted = new Promise<void>((resolve) => {
    onAbort = () => resolve();
    signal.addEventListener("abort", onAbort, { once: true });
  });
  return Promise.race([task, aborted]).finally(() => signal.removeEventListener("abort", onAbort)); // OK
}
