'use client';

import { Button, Dialog } from '@praxis/commons';
import { Check, Copy, Globe, Lock, Share2 } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { rutaDeDocumento } from './contexto';

type Acceso = 'none' | 'view' | 'edit';

const ETIQUETAS: Record<Acceso, { titulo: string; ayuda: string }> = {
  none: { titulo: 'Solo el equipo del proyecto', ayuda: 'Quien no esté en el proyecto no puede abrirlo.' },
  view: { titulo: 'Cualquiera con el enlace puede leer', ayuda: 'Hace falta iniciar sesión en Praxis.' },
  edit: { titulo: 'Cualquiera con el enlace puede editar', ayuda: 'Hace falta iniciar sesión en Praxis.' },
};

/**
 * Compartir un documento: quién puede abrirlo además del equipo del proyecto.
 *
 * El equipo del proyecto siempre entra, con lo que le dé su papel. Para el resto
 * hay tres niveles —nadie, leer o editar— y siempre con sesión iniciada: no hay
 * enlaces anónimos.
 */
export function CompartirDocumento({ documentId }: { documentId: string }) {
  const [abierto, setAbierto] = useState(false);
  const [acceso, setAcceso] = useState<Acceso | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copiado, setCopiado] = useState(false);

  const cargar = useCallback(() => {
    setError(null);
    fetch(rutaDeDocumento(documentId))
      .then((r) => r.json())
      .then((c) => setAcceso((c?.linkAccess as Acceso) ?? 'none'))
      .catch(() => setError('No se pudo cargar el acceso.'));
  }, [documentId]);

  useEffect(() => {
    if (abierto) cargar();
    else {
      setError(null);
      setCopiado(false);
    }
  }, [abierto, cargar]);

  async function cambiar(nuevo: Acceso) {
    const anterior = acceso;
    setAcceso(nuevo);
    setError(null);
    const respuesta = await fetch(rutaDeDocumento(documentId, '/sharing'), {
      method: 'PUT',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ linkAccess: nuevo }),
    }).catch(() => null);
    if (!respuesta?.ok) {
      setAcceso(anterior);
      setError('No se pudo guardar el cambio.');
    }
  }

  const enlace = typeof window === 'undefined' ? '' : `${window.location.origin}/d/${documentId}`;

  async function copiar() {
    try {
      await navigator.clipboard.writeText(enlace);
      setCopiado(true);
      setTimeout(() => setCopiado(false), 2000);
    } catch {
      setError('No se pudo copiar el enlace.');
    }
  }

  const publico = acceso !== null && acceso !== 'none';

  return (
    <>
      <Button size="sm" variant="secondary" onClick={() => setAbierto(true)}>
        <Share2 className="mr-1.5 h-3.5 w-3.5" />
        Compartir
      </Button>
      <Dialog tone="dark" open={abierto} onClose={() => setAbierto(false)} title="Compartir" size="md">
        <div className="flex flex-col gap-5">
          <section className="flex flex-col gap-2" aria-label="Acceso general">
            <h4 className="font-sans text-xs font-semibold uppercase tracking-wide text-text-secondary">
              Acceso general
            </h4>
            <div className="flex items-center gap-3">
              <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-white/[0.06] text-text-secondary">
                {publico ? <Globe className="h-4 w-4" /> : <Lock className="h-4 w-4" />}
              </span>
              <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                <select
                  value={acceso ?? 'none'}
                  disabled={acceso === null}
                  onChange={(e) => void cambiar(e.target.value as Acceso)}
                  aria-label="Quién puede abrir el documento"
                  className="w-fit bg-transparent font-sans text-sm text-text-primary outline-none [color-scheme:dark]"
                >
                  {(Object.keys(ETIQUETAS) as Acceso[]).map((clave) => (
                    <option key={clave} value={clave}>
                      {ETIQUETAS[clave].titulo}
                    </option>
                  ))}
                </select>
                <span className="font-sans text-xs text-text-secondary">
                  {ETIQUETAS[acceso ?? 'none'].ayuda}
                </span>
              </div>
            </div>
          </section>

          {error && (
            <p role="alert" className="font-sans text-xs text-error">
              {error}
            </p>
          )}

          <div className="flex items-center gap-2 border-t border-border pt-4">
            <input
              readOnly
              value={enlace}
              aria-label="Enlace del documento"
              onFocus={(e) => e.currentTarget.select()}
              className="h-9 min-w-0 flex-1 truncate rounded-lg border border-border bg-transparent px-3 font-sans text-xs text-text-secondary outline-none"
            />
            <Button size="sm" onClick={() => void copiar()}>
              {copiado ? <Check className="mr-1.5 h-3.5 w-3.5" /> : <Copy className="mr-1.5 h-3.5 w-3.5" />}
              {copiado ? 'Copiado' : 'Copiar enlace'}
            </Button>
          </div>
        </div>
      </Dialog>
    </>
  );
}
