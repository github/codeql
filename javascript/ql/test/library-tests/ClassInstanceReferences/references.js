class Ticket {
  validate() {
    inspect(this); // $ instance=Ticket
  }
}

class Badge {
  validate() {
    inspect(this); // $ instance=Badge
  }
}

function issueCredentials() {
  return { ticket: new Ticket(), badge: new Badge() };
}

const credentials = issueCredentials();
const alias = credentials.ticket;
inspect(alias); // $ instance=Ticket
inspect(credentials.badge); // $ instance=Badge
inspect(credentials);
inspect({});

class Wallet {}
Wallet.prototype.read = require("wallet-runtime").read;

const wallet = new Wallet();
wallet.ticket = new Ticket();
wallet.badge = new Badge();
inspect(wallet.read("ticket")); // $ instance=Ticket
inspect(wallet.read("badge")); // $ instance=Badge
inspect(wallet.read("missing"));

const other = { read: Wallet.prototype.read, ticket: new Ticket() };
inspect(other.read("ticket"));

observe(fromSourceTrack, fromTrackerStep, unrelatedReference);
