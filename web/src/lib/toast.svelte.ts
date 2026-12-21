type Toast = { id: number; message: string; action?: { label: string; run: () => void } };

class Toasts {
  current = $state<Toast | null>(null);
  private timer: ReturnType<typeof setTimeout> | undefined;
  private next = 1;

  show(message: string, action?: Toast["action"], ms = 4000): void {
    clearTimeout(this.timer);
    this.current = { id: this.next++, message, action };
    this.timer = setTimeout(() => (this.current = null), ms);
  }

  dismiss(): void {
    clearTimeout(this.timer);
    this.current = null;
  }
}

export const toast = new Toasts();
