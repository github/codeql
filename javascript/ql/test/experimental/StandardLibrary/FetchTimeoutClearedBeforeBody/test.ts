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

async function clearsLaterInFinally(url: string, ms: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  let response: Response;
  try {
    response = await fetch(url, { signal: controller.signal });
  } finally {
    console.log("cleanup");
    clearTimeout(timer);
  }
  return response.text(); // $ Alert
}

async function returnsStoredResponse(url: string, ms: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  try {
    const response = await fetch(url, { signal: controller.signal });
    if (response.ok) return response;
    throw new Error("request failed");
  } finally {
    console.log("cleanup");
    clearTimeout(timer);
  }
}

async function clearsThenReturns(url: string, ms: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  const response = await fetch(url, { signal: controller.signal });
  clearTimeout(timer);
  return response;
}

async function readsStoredResponse(url: string, ms: number) {
  const response = await returnsStoredResponse(url, ms);
  const body = response.json(); // $ Alert
  return await body;
}

async function chainsBodyRead(url: string, ms: number) {
  const response = await clearsThenReturns(url, ms);
  return response.json().then(String); // $ Alert
}

async function aggregatesBodyRead(url: string, ms: number) {
  const response = await returnsWithClearedTimeout(url, ms);
  return await Promise.all([response.json()]); // $ Alert
}

async function replacesTimer(url: string, ms: number, bodyMs: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  const response = await fetch(url, { signal: controller.signal });
  clearTimeout(timer);
  const bodyTimer = setTimeout(() => controller.abort(), bodyMs);
  try {
    return await response.text(); // OK
  } finally {
    clearTimeout(bodyTimer);
  }
}

async function cancelsBothTimers(url: string, ms: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  const response = await fetch(url, { signal: controller.signal });
  clearTimeout(timer);
  const bodyTimer = setTimeout(() => controller.abort(), ms);
  clearTimeout(bodyTimer);
  return response.text(); // $ Alert
}

async function unrelatedTimer(url: string, ms: number) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  const response = await fetch(url, { signal: controller.signal });
  clearTimeout(timer);
  const other = new AbortController();
  setTimeout(() => other.abort(), ms);
  return response.text(); // $ Alert
}
