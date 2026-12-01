<template>
  <div @click="go" :class="cls" onclick="clicked()">{{ msg }}</div>
</template>
<script>
export default { data() { return { msg: 'hi' }; } };
</script>
<script lang="ts">
let n: number = 1;
</script>
