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

observe(fromSourceTrack, fromTrackerStep, unrelatedReference);
