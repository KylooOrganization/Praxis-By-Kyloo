'use client';

import { AuthPanel } from '@/components/organisms/AuthPanel';
import { BotonGoogle, BotonKyloo } from '@/components/organisms/BotonProveedor';
import { Button, Input } from '@praxis/commons/atoms';
import { useEffect, useState } from 'react';

interface Providers {
  providers: string[];
  devLogin: boolean;
}

const ERRORES: Record<string, string> = {
  cancelled: 'Cancelaste la entrada. Puedes intentarlo de nuevo.',
  invalid_state: 'El intento de entrada caducó. Vuelve a empezar.',
  provider_error: 'No pudimos verificar tu cuenta. Inténtalo de nuevo.',
  email_not_verified: 'El proveedor no ha verificado tu correo.',
  suspended: 'Esta cuenta está suspendida.',
};

/** A dónde volver tras entrar: solo rutas internas. */
function destino(): string | undefined {
  const next = new URLSearchParams(window.location.search).get('next');
  return next?.startsWith('/') && !next.startsWith('//') ? next : undefined;
}

/**
 * Entrar. No hay contraseñas: se entra con Kyloo o con Google, y en desarrollo con un
 * correo cualquiera. La página solo muestra los proveedores que el servidor tiene
 * configurados.
 */
export default function LoginPage() {
  const [config, setConfig] = useState<Providers | null>(null);
  const [error, setError] = useState('');
  const [next, setNext] = useState<string | undefined>();
  const [email, setEmail] = useState('');
  const [enviando, setEnviando] = useState(false);

  useEffect(() => {
    setNext(destino());
    const clave = new URLSearchParams(window.location.search).get('error');
    if (clave) setError(ERRORES[clave] ?? 'No se pudo iniciar sesión.');
    fetch('/api/auth/providers')
      .then((r) => r.json())
      .then(setConfig)
      .catch(() => setError('No se pudo conectar con el servidor.'));
  }, []);

  async function entrarDeDesarrollo(e: React.FormEvent) {
    e.preventDefault();
    setEnviando(true);
    setError('');
    try {
      const res = await fetch('/api/auth/dev-login', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email }),
      });
      if (!res.ok) {
        setError('El correo no es válido.');
        return;
      }
      window.location.assign(next ?? '/projects');
    } finally {
      setEnviando(false);
    }
  }

  const sinProveedores = config && config.providers.length === 0 && !config.devLogin;

  return (
    <AuthPanel>
      <div className="w-full max-w-md">
        <div className="mb-8 flex flex-col gap-1">
          <h1 className="font-display text-3xl text-text-primary">Iniciar sesión</h1>
          <p className="font-sans text-sm text-text-secondary">Bienvenido de vuelta a PRAXIS.</p>
        </div>

        {error && (
          <div role="alert" className="mb-5 flex items-start gap-2.5">
            <span className="mt-1.5 h-1.5 w-1.5 flex-none rounded-full bg-error" aria-hidden="true" />
            <p className="font-sans text-sm leading-relaxed text-error">{error}</p>
          </div>
        )}

        <div className="mx-auto flex w-full max-w-[400px] flex-col gap-3">
          {config?.providers.includes('google') && (
            <BotonGoogle next={next} texto="Continuar con Google" />
          )}
          {config?.providers.includes('kyloo') && <BotonKyloo next={next} texto="Continuar con" />}
          {sinProveedores && (
            <p className="text-center font-sans text-sm text-text-secondary">
              No hay proveedores de acceso configurados.
            </p>
          )}
        </div>

        {config?.devLogin && (
          <form
            onSubmit={entrarDeDesarrollo}
            className="mt-6 flex flex-col gap-3 border-t border-dotted border-border pt-5"
          >
            <p className="font-sans text-xs text-text-secondary">
              Solo desarrollo: entra con cualquier correo.
            </p>
            <Input
              id="email"
              type="email"
              placeholder="tu@email.com"
              autoComplete="email"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              fullWidth
              required
            />
            <Button type="submit" variant="secondary" fullWidth isLoading={enviando} disabled={enviando}>
              Entrar
            </Button>
          </form>
        )}
      </div>
    </AuthPanel>
  );
}
