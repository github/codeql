angular.module('m').component('c', {
  template: '<div ng-click="x()" onclick="y()">{{ z }}</div><script>var q = 1;</script>',
});
var other = { template: `<a href="javascript:k()">t</a>` };
var notHtml = { template: 'plain text' };
