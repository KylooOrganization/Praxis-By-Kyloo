import { ApiError } from '@praxis/commons';
import { createServerApiClient } from '@praxis/commons/auth';
import type { Metadata } from 'next';
import { DocumentoCompartido } from './DocumentoCompartido';

interface Props {
  params: Promise<{ id: string }>;
  searchParams: Promise<{ k?: string }>;
}

interface Meta {
  id: string;
  title: string;
  projectId: string;
  workspaceId: string;
  mode: 'edit' | 'read';
  isMember: boolean;
  canShare: boolean;
}

/**
 * Lo que devuelve la API para esta visita: el documento, o por qué no.
 * Se pide aquí, en el servidor, para poner el título en la pestaña y decidir
 * sin parpadeos si hace falta entrar.
 */
async function cargar(id: string) {
  try {
    const meta = await createServerApiClient().get<Meta>(`/documents/${encodeURIComponent(id)}`);
    return { estado: 'ok' as const, meta, conSesion: true };
  } catch (error) {
    if (error instanceof ApiError) {
      if (error.status === 401) return { estado: 'login' as const };
      if (error.status === 403) return { estado: 'sin-acceso' as const };
      if (error.status === 404) return { estado: 'no-existe' as const };
    }
    return { estado: 'error' as const };
  }
}

export async function generateMetadata({ params, searchParams }: Props): Promise<Metadata> {
  const [{ id }, { k }] = await Promise.all([params, searchParams]);
  const r = await cargar(id);
  return {
    title: r.estado === 'ok' ? `${r.meta.title || 'Sin título'} · Praxis` : 'Documento · Praxis',
    robots: { index: false, follow: false },
  };
}

/**
 * Un documento abierto por su enlace (E8 de `docs/PLAN-DOCUMENTOS.md`).
 *
 * Fuera de `PREFIJOS_PRIVADOS`: el guard no la intercepta —pasa, eso sí, por la
 * renovación de sesión— y es la página la que decide. Sin sesión y sin enlace
 * público, manda a entrar y vuelve aquí (`?next=`). Con sesión y sin acceso,
 * lo dice: puede que se entrara con otro correo que el invitado.
 */
export default async function DocumentoPorEnlace({ params, searchParams }: Props) {
  const [{ id }, { k }] = await Promise.all([params, searchParams]);
  const r = await cargar(id);
  const volver = `/d/${id}${k ? `?k=${encodeURIComponent(k)}` : ''}`;

  return (
    <DocumentoCompartido
      id={id}
      k={k ?? null}
      estado={r.estado}
      meta={r.estado === 'ok' ? r.meta : null}
      conSesion={r.estado === 'ok' ? r.conSesion : false}
      login={`/auth/login?next=${encodeURIComponent(volver)}`}
    />
  );
}
