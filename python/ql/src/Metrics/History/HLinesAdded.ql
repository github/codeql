/**
 * @name Added lines per file
 * @description Number of added lines per file, across the revision history in the database.
 * @kind treemap
 * @id py/historical-lines-added
 * @treemap.warnOn highValues
 * @metricType file
 * @metricAggregate avg sum max
 */
deprecated module;

import python
import external.VCS

from ModuleMetrics m, int n
where
  n =
    sum(Commit entry, int churn |
      churn = entry.getRecentAdditionsForFile(m.getFile()) and not artificialChange(entry)
    |
      churn
    ) and
  exists(m.getNumberOfLinesOfCode())
select m, n order by n desc
