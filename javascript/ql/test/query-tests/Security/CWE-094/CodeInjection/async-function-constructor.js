import express from 'express';

const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
const GeneratorFunction = Reflect.getPrototypeOf(function* () {}).constructor;
const AsyncGeneratorFunction = (async function* () {}).constructor;
const AsyncArrowFunction = (async () => {}).constructor;
const helpers = { AsyncFunction };
const other = { AsyncFunction: String };
const params = ["value"];

const app = express();

app.get('/some/path', function (req, res) {
  new AsyncFunction(req.query.code); // $ MISSING: Alert[js/code-injection]
  new AsyncFunction("a", "b", req.query.code); // $ MISSING: Alert[js/code-injection]
  new AsyncFunction(req.query.name, "return 0"); // $ MISSING: Alert[js/code-injection]
  AsyncFunction(...params, req.query.code); // $ MISSING: Alert[js/code-injection]
  new GeneratorFunction(req.query.code); // $ MISSING: Alert[js/code-injection]
  new AsyncGeneratorFunction(req.query.code); // $ MISSING: Alert[js/code-injection]
  new AsyncArrowFunction(req.query.code); // $ MISSING: Alert[js/code-injection]
  new helpers.AsyncFunction(req.query.code); // $ MISSING: Alert[js/code-injection]

  new AsyncFunction("value", "return value")(req.query.code); // OK - the code is constant
  new res.constructor(req.query.code); // OK - not a function constructor
  new other.AsyncFunction(req.query.code); // OK - the property holds String
});
