/**
 * @name Display strings of commits
 * @kind display-string
 * @id py/commit-display-strings
 * @metricType commit
 */
deprecated module;

import python
import external.VCS

from Commit c
select c.getRevisionName(), c.getMessage() + "(" + c.getDate().toString() + ")"
