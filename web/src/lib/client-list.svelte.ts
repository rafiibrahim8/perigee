import { type ClientQuery, type SortKey, select } from './client-query.ts';
import { live } from './live.svelte.ts';

export const PAGE_SIZES = [10, 25, 50, 100] as const;
const USUAL_PAGE_SIZE = 25;

const EVERYONE: ClientQuery = {
  search: '',
  status: 'all',
  expiry: 'all',
  sortBy: 'name',
  isDescending: false,
};

/** What the list shows. It stays the same when someone comes back to it. */
class ClientList {
  query = $state<ClientQuery>({ ...EVERYONE });
  #pageSize = $state<number>(USUAL_PAGE_SIZE);
  #wanted = $state.raw({ page: 1, query: '' });
  #chosen = $state.raw<ReadonlySet<number>>(new Set());

  fitting = $derived(select(live.clients, this.query));
  pageCount = $derived(Math.max(1, Math.ceil(this.fitting.length / this.#pageSize)));
  #queryNow = $derived(JSON.stringify(this.query));
  /** Another search or order starts at the beginning. */
  page = $derived(
    this.#wanted.query === this.#queryNow ? Math.min(this.#wanted.page, this.pageCount) : 1,
  );
  shown = $derived(this.fitting.slice((this.page - 1) * this.pageSize, this.page * this.pageSize));
  /** Whoever cannot be seen any more must not be changed by accident. */
  chosen = $derived(this.fitting.filter((client) => this.#chosen.has(client.id)));
  isFiltered = $derived(
    this.query.search !== '' || this.query.status !== 'all' || this.query.expiry !== 'all',
  );
  isPageChosen = $derived(
    this.shown.length > 0 && this.shown.every((client) => this.#chosen.has(client.id)),
  );

  get pageSize(): number {
    return this.#pageSize;
  }

  /** Whoever is at the top now can still be seen afterwards. */
  set pageSize(size: number) {
    const first = (this.page - 1) * this.#pageSize;
    this.#pageSize = size;
    this.goTo(Math.floor(first / size) + 1);
  }

  goTo(page: number): void {
    this.#wanted = { page, query: this.#queryNow };
  }

  sort(key: SortKey): void {
    this.query.isDescending = this.query.sortBy === key && !this.query.isDescending;
    this.query.sortBy = key;
  }

  clearFilters(): void {
    const { search, status, expiry } = EVERYONE;
    Object.assign(this.query, { search, status, expiry });
  }

  isChosen(id: number): boolean {
    return this.#chosen.has(id);
  }

  choose(ids: readonly number[], isChosen: boolean): void {
    const chosen = new Set(this.#chosen);
    for (const id of ids) {
      if (isChosen) chosen.add(id);
      else chosen.delete(id);
    }
    this.#chosen = chosen;
  }

  chooseNobody(): void {
    this.#chosen = new Set();
  }
}

export const clientList = new ClientList();
