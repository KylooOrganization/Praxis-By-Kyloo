'use client';

import { Button, Dialog, type UserProfile } from '@praxis/commons';
import type { Editor } from '@tiptap/core';
import { History } from 'lucide-react';
import { useEffect, useState } from 'react';
import { rutaDeDocumento } from './contexto';

interface Version {
  id: string;
  version: number;
  title: string;
  authorName: string | null;
  createdAt: string;
}

/** El texto plano de un documento de ProseMirror, para la vista previa de una versión. */
function textoPlano(nodo: { type?: string; text?: string; content?: unknown[] }): string {
  if (typeof nodo.text === 'string') return nodo.text;
  const hijos = (nodo.content ?? []) as (typeof nodo)[];
  const unidos = hijos.map(textoPlano).join(nodo.type === 'doc' ? '\n\n' : '');
  return unidos;
}

const cuando = new Intl.DateTimeFormat('es-MX', {
  day: 'numeric',
  month: 'short',
  hour: '2-digit',
  minute: '2-digit',
});

/**
 * Las versiones del documento: una foto del estado anterior cada cinco minutos
 * de escritura, hasta cincuenta.
 *
 * Restaurar guarda primero el estado actual como versión —así también se
 * deshace— y recarga la pantalla con el contenido recuperado.
 */
export function HistorialDeVersiones({
  documentId,
  k,
  editor,
  usersById,
}: {
  documentId: string;
  k: string | null;
  editor: Editor | null;
  usersById?: Map<string, UserProfile>;
}) {
  void usersById;
  void editor;
  const [abierto, setAbierto] = useState(false);
  const [versiones, setVersiones] = useState<Version[] | null>(null);
  const [elegida, setElegida] = useState<{ id: string; texto: string } | null>(null);
  const [restaurando, setRestaurando] = useState(false);

  useEffect(() => {
    if (!abierto) return;
    fetch(rutaDeDocumento(documentId, '/revisions', k))
      .then((r) => r.json())
      .then((c) => setVersiones(Array.isArray(c) ? c : []))
      .catch(() => setVersiones([]));
  }, [abierto, documentId, k]);

  function ver(id: string) {
    fetch(rutaDeDocumento(documentId, `/revisions/${id}`, k))
      .then((r) => r.json())
      .then((c) => c?.content && setElegida({ id, texto: textoPlano(c.content) }));
  }

  async function restaurar() {
    if (!elegida) return;
    setRestaurando(true);
    const respuesta = await fetch(rutaDeDocumento(documentId, `/revisions/${elegida.id}/restore`, k), {
      method: 'POST',
    }).catch(() => null);
    setRestaurando(false);
    if (respuesta?.ok) window.location.reload();
  }

  return (
    <>
      <button
        type="button"
        onClick={() => setAbierto(true)}
        title="Historial de versiones"
        aria-label="Historial de versiones"
        className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg text-text-secondary transition-colors hover:bg-white/[0.07] hover:text-text-primary"
      >
        <History className="h-4 w-4" />
      </button>
      <Dialog
        tone="dark"
        open={abierto}
        onClose={() => setAbierto(false)}
        title="Historial"
        size="xl"
      >
        <div className="grid min-h-[50vh] gap-4 sm:grid-cols-[14rem_1fr]">
          <ul className="flex flex-col border-border sm:border-r sm:pr-3">
            {versiones === null && (
              <li className="font-sans text-sm text-text-secondary">Cargando…</li>
            )}
            {versiones?.length === 0 && (
              <li className="font-sans text-sm text-text-secondary">Todavía no hay versiones.</li>
            )}
            {versiones?.map((v) => (
              <li key={v.id}>
                <button
                  type="button"
                  onClick={() => ver(v.id)}
                  className={`flex w-full cursor-pointer flex-col items-start rounded-lg px-2.5 py-2 text-left transition-colors ${
                    elegida?.id === v.id ? 'bg-white/[0.08]' : 'hover:bg-white/[0.05]'
                  }`}
                >
                  <span className="font-sans text-sm text-text-primary">
                    {cuando.format(new Date(v.createdAt))}
                  </span>
                  <span className="truncate font-sans text-[11px] text-text-secondary">
                    {v.authorName || v.title}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          <div className="flex min-w-0 flex-col gap-4">
            {elegida ? (
              <>
                <div className="max-h-[55vh] overflow-y-auto rounded-xl border border-border p-4">
                  <p className="whitespace-pre-wrap font-sans text-sm text-text-primary">
                    {elegida.texto || 'Documento vacío'}
                  </p>
                </div>
                {editor?.isEditable && (
                  <div>
                    <Button size="sm" isLoading={restaurando} onClick={restaurar}>
                      Restaurar esta versión
                    </Button>
                  </div>
                )}
              </>
            ) : (
              <p className="font-sans text-sm text-text-secondary">Elige una versión para verla.</p>
            )}
          </div>
        </div>
      </Dialog>
    </>
  );
}
