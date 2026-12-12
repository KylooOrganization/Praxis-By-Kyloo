'use client';

import { createContext, useContext } from 'react';

/**
 * Lo que las vistas de nodo necesitan del documento que las contiene: se
 * pintan en portales de React dentro de `EditorContent`, así que el contexto
 * les llega aunque ProseMirror las monte por su cuenta.
 */
export interface ContextoDelDocumento {
  documentId: string;
  /** Token del enlace compartido, si se entró por él: las imágenes lo necesitan. */
  k: string | null;
  editable: boolean;
  /** Con sesión: las vistas previas de enlaces se piden al gateway con ella. */
  conSesion: boolean;
  subirImagen: (archivo: File) => Promise<string | null>;
}

export const Contexto = createContext<ContextoDelDocumento | null>(null);

export function useDocumento(): ContextoDelDocumento {
  const valor = useContext(Contexto);
  if (!valor) throw new Error('Vista de nodo fuera de un DocumentEditor');
  return valor;
}

/** `/api/documents/<id><resto>`. El parámetro `k` se conserva por compatibilidad y no se usa. */
export function rutaDeDocumento(documentId: string, resto = '', _k: string | null = null): string {
  return `/api/documents/${documentId}${resto}`;
}

/** Las imágenes se guardan con su ruta (`/api/document-assets/<id>`) y se sirven tal cual. */
export function srcDeImagen(src: string, _k: string | null = null): string {
  return src;
}
