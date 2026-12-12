import { KylooWordmark } from '@praxis/commons';

/**
 * Un botón de «Continuar con …».
 *
 * Es un **enlace**, no un `fetch`: la entrada es una redirección de página entera al
 * proveedor y de vuelta, y eso un navegador solo lo sigue como navegación.
 */
const CLASES =
  'flex h-10 w-full items-center justify-center gap-2 rounded-lg border border-border bg-surface-elevated text-sm font-medium text-text-primary no-underline transition-colors hover:border-border-strong hover:bg-surface';

function hrefDe(provider: 'kyloo' | 'google', next?: string) {
  return `/api/auth/${provider}/start${next ? `?redirect=${encodeURIComponent(next)}` : ''}`;
}

export function BotonKyloo({ next, texto }: { next?: string; texto: string }) {
  return (
    <a href={hrefDe('kyloo', next)} className={CLASES}>
      {texto}
      <KylooWordmark className="h-4 w-auto" aria-label="Kyloo" role="img" />
    </a>
  );
}

export function BotonGoogle({ next, texto }: { next?: string; texto: string }) {
  return (
    <a href={hrefDe('google', next)} className={CLASES}>
      <svg width="16" height="16" viewBox="0 0 48 48" aria-hidden="true">
        <path fill="#EA4335" d="M24 9.5c3.5 0 6.6 1.2 9.1 3.6l6.8-6.8C35.8 2.4 30.3 0 24 0 14.6 0 6.5 5.4 2.6 13.2l7.9 6.1C12.4 13.6 17.7 9.5 24 9.5z" />
        <path fill="#4285F4" d="M46.1 24.5c0-1.6-.1-3.1-.4-4.5H24v9h12.4c-.5 2.9-2.2 5.3-4.6 6.9l7.4 5.7c4.3-4 6.9-9.9 6.9-17.1z" />
        <path fill="#FBBC05" d="M10.5 28.7a14.5 14.5 0 0 1 0-9.4l-7.9-6.1a24 24 0 0 0 0 21.6l7.9-6.1z" />
        <path fill="#34A853" d="M24 48c6.5 0 11.9-2.1 15.9-5.8l-7.4-5.7c-2.1 1.4-4.8 2.3-8.5 2.3-6.3 0-11.6-4.1-13.5-9.8l-7.9 6.1C6.5 42.6 14.6 48 24 48z" />
      </svg>
      {texto}
    </a>
  );
}
