import cpp

// The test depends on `a_user.cpp` being extracted first, so that the in-class
// declaration of `Derived::set` gets its own declaration-only entity.
from string name
where name = "set"
select name, count(@function f | functions(f, name, _))
