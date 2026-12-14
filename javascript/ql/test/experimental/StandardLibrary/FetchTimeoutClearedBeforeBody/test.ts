async function clearsBeforeReading(url: string, ms: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  const response = await fetch(url, { signal: controller.signal });
  clearTimeout(timer);
  return response.json(); // $ Alert
}

async function returnsWithClearedTimeout(url: string, ms: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  try {
    return await fetch(url, { signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

async function readsAfterReturnedResponse(url: string, ms: number) {
  const response = await returnsWithClearedTimeout(url, ms);
  return response.text(); // $ Alert
}

const platform = {
  request: globalThis.fetch.bind(globalThis),
  start: globalThis.setTimeout.bind(globalThis),
  stop: globalThis.clearTimeout.bind(globalThis),
};

async function returnsFromInjectedFetcher(deps: typeof platform, url: string, ms: number) {
  const controller = new AbortController();
  const timer = deps.start(() => controller.abort(), ms);
  try {
    return await deps.request(url, { signal: controller.signal });
  } finally {
    deps.stop(timer);
  }
}

async function readsFromInjectedFetcher(url: string, ms: number) {
  const response = await returnsFromInjectedFetcher(platform, url, ms);
  return response.arrayBuffer(); // $ Alert
}

async function keepsTimeoutDuringRead(url: string, ms: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  try {
    const response = await fetch(url, { signal: controller.signal });
    return await response.json(); // OK
  } finally {
    clearTimeout(timer);
  }
}

async function readsOnlyHeaders(url: string, ms: number) {
  const response = await returnsWithClearedTimeout(url, ms);
  return response.headers.get("content-type"); // OK
}

async function usesTimeoutSignal(url: string, ms: number) {
  const response = await fetch(url, { signal: AbortSignal.timeout(ms) });
  return response.text(); // OK
}

async function usesSeparateBodyTimeout(url: string, ms: number) {
  const response = await returnsWithClearedTimeout(url, ms);
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const deadline = new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new Error("Body read timed out")), ms);
    });
    return await Promise.race([response.text(), deadline]); // OK
  } finally {
    clearTimeout(timer);
  }
}
