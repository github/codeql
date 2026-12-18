import rust

from Function f
where f.getFile().getBaseName() = ["only_a.rs", "orphan.rs"]
select f, f.getName()
