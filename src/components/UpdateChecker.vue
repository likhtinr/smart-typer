<template>
  <button @click="open = true">{{ t('menu.checkUpdates') }}</button>
  <UpdateModal :is-open="open" @close="open = false" />
</template>
<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import UpdateModal from './UpdateModal.vue'
const { t } = useI18n()
const open = ref(false)
</script>
