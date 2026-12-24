<script lang="ts">
  import Modal from './Modal.svelte';
  import Icon from '../icons/Icon.svelte';
  import type { User } from '../api';
  import { theme } from '../theme.svelte';
  import { placeholderAvatar } from '../placeholder';

  let {
    users,
    current,
    onPick,
    onLogout,
    onOpenTheme,
    onClose,
  }: {
    users: User[];
    current: string;
    onPick: (id: string) => void;
    onLogout: () => void;
    onOpenTheme: () => void;
    onClose: () => void;
  } = $props();
</script>

<Modal title="Account" sub="Admins can view the library as another user; everyone can sign out" icon="user-round" {onClose}>
  <div class="pk-list">
    {#each users as u (u.id)}
      <button class="pk-listrow" onclick={() => { onPick(u.id); onClose(); }}>
        <img src={u.avatar_url || placeholderAvatar(u.name)} alt={u.name} />
        <div class="pk-listrow-main">
          <div class="pk-listrow-name">{u.name}</div>
          <div class="pk-listrow-sub">{u.email}</div>
        </div>
        {#if u.id === current}
          <span class="pk-pill is-on pk-listrow-act"><Icon name="check" size={12} />Current</span>
        {/if}
      </button>
    {/each}
  </div>
  <button class="pk-listrow" style="width:100%;margin-top:12px;text-align:left" onclick={onOpenTheme}>
    <span class="pk-listrow-ic"><Icon name="palette" size={16} /></span>
    <span class="pk-listrow-main">
      <span class="pk-listrow-name" style="display:block">Theme</span>
      <span class="pk-listrow-sub">{theme.current.name}</span>
    </span>
    <Icon name="chevron-right" size={16} />
  </button>
  <button class="pk-btn pk-btn-ghost" style="width:100%;margin-top:12px;justify-content:center" onclick={() => { onClose(); onLogout(); }}>
    <Icon name="log-out" size={15} />Sign out
  </button>
</Modal>
