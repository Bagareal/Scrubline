<script lang="ts">
  // Stroke icons, drawn inline so the app needs nothing from the network.
  type Name =
    | 'lock' | 'search' | 'share' | 'grid' | 'list' | 'settings' | 'plus' | 'back'
    | 'more' | 'trash' | 'edit' | 'download' | 'box' | 'chevron-left' | 'chevron-right'
    | 'check' | 'close' | 'fingerprint' | 'camera' | 'copy' | 'rotate-left' | 'rotate-right'

  let { name, size = 20 }: { name: Name; size?: number } = $props()
</script>

<svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
  {#if name === 'lock'}
    <rect x="5" y="11" width="14" height="9" rx="2" /><path d="M8 11V8a4 4 0 0 1 8 0v3" />
  {:else if name === 'search'}
    <circle cx="11" cy="11" r="7" /><path d="M20 20l-3.5-3.5" />
  {:else if name === 'share'}
    <path d="M12 15V3M7 8l5-5 5 5" /><path d="M5 13v6a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-6" />
  {:else if name === 'grid'}
    <rect x="4" y="4" width="7" height="7" rx="2" /><rect x="13" y="4" width="7" height="7" rx="2" />
    <rect x="4" y="13" width="7" height="7" rx="2" /><rect x="13" y="13" width="7" height="7" rx="2" />
  {:else if name === 'list'}
    <path d="M8 6h12M8 12h12M8 18h12" /><circle cx="4" cy="6" r="1" /><circle cx="4" cy="12" r="1" /><circle cx="4" cy="18" r="1" />
  {:else if name === 'settings'}
    <circle cx="12" cy="12" r="3" />
    <path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1" />
  {:else if name === 'plus'}
    <path d="M12 5v14M5 12h14" />
  {:else if name === 'back' || name === 'chevron-left'}
    <path d="M15 6l-6 6 6 6" />
  {:else if name === 'chevron-right'}
    <path d="M9 6l6 6-6 6" />
  {:else if name === 'more'}
    <circle cx="5" cy="12" r="1" /><circle cx="12" cy="12" r="1" /><circle cx="19" cy="12" r="1" />
  {:else if name === 'trash'}
    <path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" />
  {:else if name === 'edit'}
    <path d="M4 20h4L19 9l-4-4L4 16z" />
  {:else if name === 'download'}
    <path d="M12 3v12M7 10l5 5 5-5" /><path d="M5 21h14" />
  {:else if name === 'box'}
    <rect x="4" y="7" width="16" height="10" rx="1" />
  {:else if name === 'check'}
    <path d="M5 12l5 5 9-10" />
  {:else if name === 'close'}
    <path d="M6 6l12 12M18 6L6 18" />
  {:else if name === 'camera'}
    <path d="M4 8h3l2-3h6l2 3h3a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1z" /><circle cx="12" cy="13.5" r="3.5" />
  {:else if name === 'rotate-right'}
    <path d="M20 5v6h-6" /><path d="M20 11a8 8 0 1 0-2.3 5.7" />
  {:else if name === 'rotate-left'}
    <path d="M4 5v6h6" /><path d="M4 11a8 8 0 1 1 2.3 5.7" />
  {:else if name === 'copy'}
    <rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V6a2 2 0 0 1 2-2h8" />
  {:else if name === 'fingerprint'}
    <path d="M12 11v3a8 8 0 0 1-1.5 4.5" /><path d="M8.5 7.5A5 5 0 0 1 17 11v2a12 12 0 0 1-.8 4.3" />
    <path d="M5 9.5A8 8 0 0 1 19.5 8" /><path d="M7 12a5 5 0 0 1 .4-2" /><path d="M7 15v-3" />
  {/if}
</svg>
