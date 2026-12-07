/** Serialize configuration writes and keep the newest visible options authoritative. */
export type SavedSettings<Result> = { revision: number; result: Result };

export class SettingsSaveQueue<Options, Result> {
  private readonly save: (options: Options) => Promise<Result>;
  private latest: Options | undefined;
  private revision = 0;
  private persistedRevision = 0;
  private running: Promise<void> | null = null;
  private saved: SavedSettings<Result> | undefined;

  constructor(save: (options: Options) => Promise<Result>) {
    this.save = save;
  }

  get options(): Options | undefined { return this.latest; }
  get version(): number { return this.revision; }
  get dirty(): boolean { return this.persistedRevision < this.revision; }

  initialize(options: Options): void {
    if (this.latest === undefined) this.latest = structuredClone(options);
  }

  update(options: Options): void {
    this.latest = structuredClone(options);
    this.revision += 1;
  }

  /** A status refresh or old save response cannot replace a newer local choice. */
  reconcile<View extends { config: { options: Options } }>(view: View): View {
    this.initialize(view.config.options);
    return { ...view, config: { ...view.config, options: this.latest as Options } };
  }

  async flush(): Promise<SavedSettings<Result> | undefined> {
    const persistedAtEntry = this.persistedRevision;
    while (this.dirty) {
      if (!this.running) {
        const work = Promise.resolve().then(async () => {
          while (this.dirty) {
            const revision = this.revision;
            const options = structuredClone(this.latest as Options);
            const result = await this.save(options);
            this.persistedRevision = revision;
            this.saved = { revision, result };
          }
        });
        this.running = work;
        // Both outcomes have handlers immediately. A failed write stays dirty;
        // the caller sees the rejection and a later explicit flush can retry.
        void work.then(
          () => { if (this.running === work) this.running = null; },
          () => { if (this.running === work) this.running = null; },
        );
      }
      await this.running;
    }
    // A later no-op barrier must not replay an old full View after a directory
    // change, shader reset, or status refresh updated its other fields.
    return this.persistedRevision > persistedAtEntry ? this.saved : undefined;
  }

  /** The launch/build callback is never invoked after an unsuccessful save. */
  async afterSave<ActionResult>(action: (saved: SavedSettings<Result> | undefined) => Promise<ActionResult>): Promise<ActionResult> {
    const saved = await this.flush();
    return action(saved);
  }
}
