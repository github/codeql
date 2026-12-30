function test() {
  var target = document.location.search // $ Source

  $('myId').html(sanitize ? DOMPurify.sanitize(target) : target);

  $('myId').html(target); // $ Alert

  var tainted = target;
  $('myId').html(tainted); // $ Alert
  if (sanitize) {
    tainted = DOMPurify.sanitize(tainted);
  }
  $('myId').html(tainted);

  inner(target);
  function inner(x) {
    $('myId').html(x); // $ Alert
    if (sanitize) {
      x = DOMPurify.sanitize(x);
    }
    $('myId').html(x);
  }
}

function badSanitizer() {
  var target = document.location.search // $ Source

  function sanitizeBad(x) {
    return x; // No sanitization;
  }
  var tainted2 = target;
  $('myId').html(tainted2); // $ Alert
  if (sanitize) {
    tainted2 = sanitizeBad(tainted2);
  }
  $('myId').html(tainted2); // $ Alert

  var tainted3 = target;
  $('myId').html(tainted3); // $ Alert
  if (sanitize) {
    tainted3 = sanitizeBad(tainted3);
  }
  $('myId').html(tainted3); // $ Alert

  $('myId').html(sanitize ? sanitizeBad(target) : target); // $ Alert
}

function rephinedOptionalSanitizer() {
  var target = document.location.search; // $ Source

  var rephined = target;
  if (sanitize) {
    rephined = DOMPurify.sanitize(rephined);
  }
  if (typeof rephined === "string") {
    console.log("ok");
  }
  $('myId').html(rephined);

  var reassigned = target;
  if (sanitize) {
    reassigned = DOMPurify.sanitize(reassigned);
  }
  if (other) {
    reassigned = target;
  }
  $('myId').html(reassigned); // $ Alert

  var safeFallback = target;
  if (sanitize) {
    safeFallback = DOMPurify.sanitize(safeFallback);
  }
  if (other) {
    safeFallback = "<p>Empty</p>";
  }
  $('myId').html(safeFallback);

  var checkedFallback = target;
  if (sanitize) {
    checkedFallback = DOMPurify.sanitize(checkedFallback);
  }
  if (!checkedFallback) {
    checkedFallback = "<p>Empty</p>";
  }
  $('myId').html(checkedFallback);

  var switchSanitized = target;
  switch (mode) {
    case "sanitize":
      switchSanitized = DOMPurify.sanitize(switchSanitized);
      break;
  }
  if (!switchSanitized) {
    switchSanitized = "<p>Empty</p>";
  }
  $('myId').html(switchSanitized); // $ SPURIOUS: Alert - switch cases have no ConditionGuardNode

  var domObj = {};
  if (sanitize) {
    domObj = DOMPurify.sanitize(domObj, { RETURN_DOM: true });
  }
  domObj.payload = target;
  $('myId').html(domObj.payload); // $ Alert
}

function elseBranchOptionalSanitizer() {
  var target = document.location.search; // $ Source

  var elseSink = target;
  if (sanitize) {
    elseSink = DOMPurify.sanitize(elseSink);
  } else {
    $('myId').html(elseSink); // $ Alert
  }
  $('myId').html(elseSink); // $ SPURIOUS: Alert - read in else branch disables guard barrier and single-next-ref phi is elided

  var elseRead = target;
  if (sanitize) {
    elseRead = DOMPurify.sanitize(elseRead);
  } else {
    console.log(elseRead);
  }
  $('myId').html(elseRead); // $ SPURIOUS: Alert - read in else branch disables guard barrier and single-next-ref phi is elided

  var elseSinkBranchedUse = target;
  if (sanitize) {
    elseSinkBranchedUse = DOMPurify.sanitize(elseSinkBranchedUse);
  } else {
    $('myId').html(elseSinkBranchedUse); // $ Alert
  }
  if (other) {
    $('myId').html(elseSinkBranchedUse);
  } else {
    $('myId').html(elseSinkBranchedUse);
  }
}
