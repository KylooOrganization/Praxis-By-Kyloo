'use client';

import {
  Callout,
  ImagenDeDocumento,
  LinkCard,
  extensionesDelDocumento,
  jsonAMarkdown,
  markdownAJson,
  reconocerProveedor,
} from '@praxis/editor-schema';
import type { AnyExtension, Editor, JSONContent } from '@tiptap/core';
import { DragHandle } from '@tiptap/extension-drag-handle-react';
import { Dropcursor, Gapcursor, Placeholder, TrailingNode, UndoRedo } from '@tiptap/extensions';
import type { Node as NodoPM } from '@tiptap/pm/model';
import { EditorContent, ReactNodeViewRenderer, useEditor } from '@tiptap/react';
import { CloudOff, GripVertical, LoaderCircle, Plus, TriangleAlert } from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { BarraDeFormatoMovil } from './BarraDeFormatoMovil';
import { Burbuja } from './Burbuja';
import { VistaAviso } from './VistaAviso';
import { VistaImagen } from './VistaImagen';
import { VistaTabla } from './VistaTabla';
import { VistaTarjeta } from './VistaTarjeta';
import { crearBarra } from './barra';
import { bloquesDisponibles } from './bloques';
import { Contexto, type ContextoDelDocumento, rutaDeDocumento } from './contexto';
import './editor.css';

/** Tope y formatos de las imágenes: los mismos que comprueba el gateway (E6). */
const MAX_IMAGEN = 5 * 1024 * 1024;
const FORMATOS = ['image/png', 'image/jpeg', 'image/gif', 'image/webp'];

export type ModoDelDocumento = 'edit' | 'read';

/**
 * Un enlace pegado solo: los vídeos y los diseños se incrustan, que es lo que
 * se quiere ver; los archivos de Google van como tarjeta, porque si son
 * privados el incrustado solo se ve con sesión de Google. Se cambia con un clic.
 */
function modoAlPegar(url: string): 'card' | 'embed' {
  const p = reconocerProveedor(url);
  if (!p?.embed) return 'card';
  return ['youtube', 'loom', 'vimeo', 'figma', 'miro'].includes(p.id) ? 'embed' : 'card';
}

/**
 * ¿Este texto pegado es Markdown? Basta una señal de bloque (título, lista,
 * cita, código, tabla, regla) o dos de línea (negrita, enlace, código en
 * línea). Una frase suelta no lo es: ahí se pega como texto normal.
 */
function pareceMarkdown(texto: string): boolean {
  if (!texto.includes('\n') && !/^#{1,6}\s|^```/.test(texto)) return false;
  if (/^(#{1,6}\s|>\s|[-*+]\s|\d+\.\s|```|\|.+\||-{3,}$)/m.test(texto)) return true;
  const senales = [/\*\*[^*\n]+\*\*/, /\[[^\]\n]+\]\([^)\n]+\)/, /`[^`\n]+`/];
  return senales.filter((r) => r.test(texto)).length >= 2;
}

/**
 * Dos o más líneas que empiezan por «# » en el texto plano: es Markdown en
 * crudo aunque el portapapeles traiga HTML (un bloque de código de un chat
 * llega como `<pre>`). Una página renderizada, en cambio, pega «Título», sin
 * almohadillas.
 */
function tituloLiteral(texto: string): boolean {
  return (texto.match(/^#{1,6}\s+\S/gm)?.length ?? 0) >= 2;
}

/**
 * El portapapeles trae HTML de verdad —una página web, Word, Notion— cuando
 * tiene estructura: ahí manda el HTML. Un editor de código (VS Code) manda
 * HTML solo con `<span>` de color, y ese es Markdown en crudo.
 */
function htmlConEstructura(html: string): boolean {
  return /<(h[1-6]|ul|ol|li|table|blockquote|pre|strong|em|b|i|a)[\s>]/i.test(html);
}

/** El documento tal como lo sirve la API: contenido de ProseMirror y la versión que se guarda sobre él. */
interface Cargado {
  content: JSONContent;
  version: number;
  mode: ModoDelDocumento;
}

type Carga =
  | { estado: 'cargando' }
  | { estado: 'listo'; doc: Cargado }
  | { estado: 'login' }
  | { estado: 'sin-acceso'; mensaje: string }
  | { estado: 'error'; mensaje: string };

export interface DocumentEditorProps {
  documentId: string;
  /** Token del enlace compartido (`?k=`), si se entró por él. */
  k?: string | null;
  /** Hay sesión: las vistas previas de enlaces se piden con ella. */
  conSesion: boolean;
  titulo: string;
  /** Renombrar. Sin él, el título es de solo lectura (invitados, lectores). */
  onTitulo?: (titulo: string) => void;
  /** Acciones de la cabecera: compartir, historial, borrar. Las pone quien lo usa. */
  acciones?: (modo: ModoDelDocumento, editor: Editor | null) => ReactNode;
  /** Lo que se enseña bajo el título: quién editó y cuándo. */
  subtitulo?: ReactNode;
  /** Qué hacer si hace falta sesión (la página pública manda al login). */
  alPedirSesion?: () => void;
}

/**
 * El editor de documentos: bloques con «/», asa para mover cada bloque,
 * atajos de Markdown, menú de formato, imágenes pegando o soltando y enlaces
 * que se vuelven tarjeta.
 *
 * **Se guarda solo, con control de versiones**: cada guardado manda la versión
 * sobre la que se editó (`baseVersion`). Si otra persona guardó antes, el
 * servidor responde 409 y el editor lo dice y deja elegir —recargar o conservar
 * lo escrito aquí—, en vez de que una edición pise a la otra sin avisar. No hay
 * edición simultánea.
 */
export function DocumentEditor(props: DocumentEditorProps) {
  const { documentId } = props;
  const [carga, setCarga] = useState<Carga>({ estado: 'cargando' });

  useEffect(() => {
    let vigente = true;
    setCarga({ estado: 'cargando' });
    fetch(rutaDeDocumento(documentId))
      .then(async (respuesta) => {
        const cuerpo = await respuesta.json().catch(() => null);
        if (!vigente) return;
        if (respuesta.status === 401) return setCarga({ estado: 'login' });
        if (respuesta.status === 403 || respuesta.status === 404)
          return setCarga({
            estado: 'sin-acceso',
            mensaje: cuerpo?.error?.message ?? 'No tienes acceso a este documento.',
          });
        if (!respuesta.ok)
          return setCarga({
            estado: 'error',
            mensaje: cuerpo?.error?.message ?? 'No se pudo abrir el documento.',
          });
        setCarga({
          estado: 'listo',
          doc: {
            content: cuerpo.content?.content?.length
              ? cuerpo.content
              : { type: 'doc', content: [{ type: 'paragraph' }] },
            version: cuerpo.version,
            mode: cuerpo.mode,
          },
        });
      })
      .catch(() => vigente && setCarga({ estado: 'error', mensaje: 'No se pudo abrir el documento.' }));
    return () => {
      vigente = false;
    };
  }, [documentId]);

  if (carga.estado === 'listo') return <EditorVivo {...props} doc={carga.doc} />;
  if (carga.estado === 'cargando') return <Esqueleto titulo={props.titulo} />;
  if (carga.estado === 'login') {
    return <PedirSesion alPedirSesion={props.alPedirSesion} />;
  }
  return (
    <Aviso
      titulo={carga.estado === 'sin-acceso' ? 'Sin acceso' : 'No se pudo abrir'}
      texto={carga.mensaje}
    />
  );
}

function EditorVivo({
  documentId,
  k = null,
  conSesion,
  titulo,
  onTitulo,
  acciones,
  subtitulo,
  doc,
}: DocumentEditorProps & { doc: Cargado }) {
  const editable = doc.mode === 'edit';

  type EstadoGuardado = 'guardado' | 'pendiente' | 'guardando' | 'conflicto' | 'error';
  const [estadoGuardado, setEstadoGuardado] = useState<EstadoGuardado>('guardado');
  const [aviso, setAviso] = useState<string | null>(null);
  const versionRef = useRef(doc.version);
  const sucioRef = useRef(false);
  const guardandoRef = useRef(false);
  const temporizador = useRef<ReturnType<typeof setTimeout> | null>(null);
  const editorRef = useRef<Editor | null>(null);

  /** Manda lo escrito. Si se escribió algo mientras volaba la petición, vuelve a guardar. */
  const guardar = useCallback(
    async (alSalir = false) => {
      const editor = editorRef.current;
      if (!editor || !sucioRef.current || guardandoRef.current) return;
      guardandoRef.current = true;
      sucioRef.current = false;
      setEstadoGuardado('guardando');
      const contenido = editor.getJSON();
      try {
        const respuesta = await fetch(rutaDeDocumento(documentId), {
          method: 'PUT',
          headers: { 'content-type': 'application/json' },
          keepalive: alSalir,
          body: JSON.stringify({
            content: contenido,
            markdown: jsonAMarkdown(contenido),
            baseVersion: versionRef.current,
          }),
        });
        const cuerpo = await respuesta.json().catch(() => null);
        if (respuesta.ok) {
          versionRef.current = cuerpo.version;
          setEstadoGuardado(sucioRef.current ? 'pendiente' : 'guardado');
        } else if (respuesta.status === 409) {
          sucioRef.current = true;
          setEstadoGuardado('conflicto');
        } else {
          sucioRef.current = true;
          setEstadoGuardado('error');
        }
      } catch {
        sucioRef.current = true;
        setEstadoGuardado('error');
      } finally {
        guardandoRef.current = false;
        if (sucioRef.current && !alSalir) programarGuardado();
      }
    },
    // biome-ignore lint/correctness/useExhaustiveDependencies: programarGuardado se declara abajo y usa esta misma función
    [documentId],
  );

  const programarGuardado = useCallback(() => {
    if (temporizador.current) clearTimeout(temporizador.current);
    temporizador.current = setTimeout(() => {
      if (estadoRef.current === 'conflicto') return;
      void guardar();
    }, 1200);
  }, [guardar]);
  const estadoRef = useRef<EstadoGuardado>('guardado');
  estadoRef.current = estadoGuardado;

  /** Tras un conflicto: se conserva lo escrito aquí sobre la versión más reciente. */
  const conservarMiVersion = useCallback(async () => {
    const respuesta = await fetch(rutaDeDocumento(documentId)).catch(() => null);
    const cuerpo = await respuesta?.json().catch(() => null);
    if (!respuesta?.ok) {
      setAviso('No se pudo consultar la versión nueva.');
      return;
    }
    versionRef.current = cuerpo.version;
    setEstadoGuardado('pendiente');
    void guardar();
  }, [documentId, guardar]);

  /* Al cerrar la pestaña o salir de la pantalla no se pierde lo último escrito. */
  useEffect(() => {
    const alSalir = () => void guardar(true);
    const alOcultar = () => document.visibilityState === 'hidden' && alSalir();
    window.addEventListener('pagehide', alSalir);
    document.addEventListener('visibilitychange', alOcultar);
    return () => {
      window.removeEventListener('pagehide', alSalir);
      document.removeEventListener('visibilitychange', alOcultar);
      if (temporizador.current) clearTimeout(temporizador.current);
      void guardar(true);
    };
  }, [guardar]);

  useEffect(() => {
    if (!aviso) return;
    const t = setTimeout(() => setAviso(null), 4000);
    return () => clearTimeout(t);
  }, [aviso]);

  const subirImagen = useCallback(
    async (archivo: File): Promise<string | null> => {
      if (!FORMATOS.includes(archivo.type)) {
        setAviso('Solo imágenes PNG, JPEG, GIF o WebP.');
        return null;
      }
      if (archivo.size > MAX_IMAGEN) {
        setAviso('La imagen pasa de 5 MB.');
        return null;
      }
      const datos = new FormData();
      datos.append('file', archivo);
      setAviso('Subiendo la imagen…');
      const respuesta = await fetch(rutaDeDocumento(documentId, '/assets', k), {
        method: 'POST',
        body: datos,
      }).catch(() => null);
      const cuerpo = await respuesta?.json().catch(() => null);
      if (!respuesta?.ok || !cuerpo?.url) {
        setAviso(cuerpo?.error?.message ?? 'No se pudo subir la imagen.');
        return null;
      }
      setAviso(null);
      return cuerpo.url as string;
    },
    [documentId, k],
  );

  const inputImagen = useRef<HTMLInputElement>(null);

  const insertarImagenes = useCallback(
    async (archivos: File[], posicion?: number) => {
      for (const archivo of archivos) {
        const src = await subirImagen(archivo);
        const editor = editorRef.current;
        if (!src || !editor) continue;
        const nodo = { type: 'image', attrs: { src, alt: archivo.name.replace(/\.[^.]+$/, '') } };
        if (posicion !== undefined) editor.chain().focus().insertContentAt(posicion, nodo).run();
        else editor.chain().focus().insertContent(nodo).run();
      }
    },
    [subirImagen],
  );

  const bloques = useMemo(() => bloquesDisponibles(() => inputImagen.current?.click()), []);

  const extensiones = useMemo<AnyExtension[]>(() => {
    const vistas: Record<string, AnyExtension> = {
      callout: Callout.extend({ addNodeView: () => ReactNodeViewRenderer(VistaAviso) }),
      linkCard: LinkCard.extend({ addNodeView: () => ReactNodeViewRenderer(VistaTarjeta) }),
      image: ImagenDeDocumento.extend({ addNodeView: () => ReactNodeViewRenderer(VistaImagen) }),
    };
    return [
      ...extensionesDelDocumento().map((e) =>
        e.name === 'tableKit'
          ? e.configure({ table: { resizable: false, cellMinWidth: 120, View: VistaTabla } })
          : (vistas[e.name] ?? e),
      ),
      UndoRedo,
      Placeholder.configure({
        placeholder: ({ node }) =>
          node.type.name === 'heading'
            ? `Título ${node.attrs.level}`
            : 'Escribe, o presiona «/» para insertar un bloque',
        showOnlyCurrent: true,
        includeChildren: false,
      }),
      Dropcursor.configure({ color: 'var(--color-primary)', width: 2 }),
      Gapcursor,
      TrailingNode,
      crearBarra(() => bloques),
    ];
  }, [bloques]);

  const editor = useEditor(
    {
      immediatelyRender: false,
      editable,
      content: doc.content,
      extensions: extensiones,
      onUpdate: () => {
        if (!editable) return;
        sucioRef.current = true;
        if (estadoRef.current !== 'conflicto') setEstadoGuardado('pendiente');
        programarGuardado();
      },
      editorProps: {
        attributes: {
          class: 'documento-praxis',
          'aria-label': 'Contenido del documento',
        },
        /**
         * Pegar:
         * - imágenes → se suben y entran como bloque;
         * - Markdown (de un .md o del portapapeles de un editor) → bloques;
         * - un enlace solo, en una línea vacía → tarjeta (o incrustado si el
         *   servicio lo permite). En medio de un texto, sigue siendo un enlace.
         */
        handlePaste(view, evento) {
          const archivos = [...(evento.clipboardData?.files ?? [])].filter((f) =>
            f.type.startsWith('image/'),
          );
          if (archivos.length > 0) {
            void insertarImagenes(archivos);
            return true;
          }
          const texto = evento.clipboardData?.getData('text/plain').trim() ?? '';
          const html = evento.clipboardData?.getData('text/html') ?? '';
          if (
            texto &&
            pareceMarkdown(texto) &&
            (!htmlConEstructura(html) || tituloLiteral(texto))
          ) {
            editorRef.current
              ?.chain()
              .focus()
              .insertContent(markdownAJson(texto).content ?? [])
              .run();
            return true;
          }
          const { $from, empty } = view.state.selection;
          if (
            empty &&
            /^https?:\/\/\S+$/i.test(texto) &&
            $from.parent.type.name === 'paragraph' &&
            $from.parent.content.size === 0
          ) {
            editorRef.current
              ?.chain()
              .focus()
              .insertContent({
                type: 'linkCard',
                attrs: { url: texto, display: modoAlPegar(texto) },
              })
              .run();
            return true;
          }
          return false;
        },
        handleDrop(view, evento, _slice, movido) {
          if (movido) return false;
          const archivos = [...(evento.dataTransfer?.files ?? [])].filter((f) =>
            f.type.startsWith('image/'),
          );
          if (archivos.length === 0) return false;
          evento.preventDefault();
          const pos = view.posAtCoords({ left: evento.clientX, top: evento.clientY })?.pos;
          void insertarImagenes(archivos, pos);
          return true;
        },
      },
    },
    [extensiones],
  );
  editorRef.current = editor;

  useEffect(() => {
    editor?.setEditable(editable);
  }, [editor, editable]);

  const contexto = useMemo<ContextoDelDocumento>(
    () => ({ documentId, k, editable, conSesion, subirImagen }),
    [documentId, k, editable, conSesion, subirImagen],
  );

  /* El nodo sobre el que está el asa, para el «+» de insertar debajo. */
  const nodoDelAsa = useRef<{ nodo: NodoPM; pos: number } | null>(null);
  function insertarDebajo() {
    const actual = nodoDelAsa.current;
    if (!editor || !actual) return;
    const destino = actual.pos + actual.nodo.nodeSize;
    editor
      .chain()
      .insertContentAt(destino, { type: 'paragraph', content: [{ type: 'text', text: '/' }] })
      .focus(destino + 2)
      .run();
  }

  return (
    <Contexto.Provider value={contexto}>
      {/* A ancho completo: con `max-w-3xl` centrado, en un monitor grande el
          texto ocupaba un tercio y el resto eran márgenes. El padding lateral
          deja sitio al asa de arrastre, que cuelga a la izquierda del bloque. */}
      <div className="flex w-full flex-col gap-2 px-6 pb-24 sm:px-10 lg:px-14">
        <header className="flex flex-col gap-3 pb-2">
          <div className="flex min-h-7 flex-wrap items-center justify-end gap-3">
            <EstadoDeGuardado estado={estadoGuardado} editable={editable} />
            {acciones?.(doc.mode, editor)}
          </div>
          <Titulo valor={titulo} onCambio={editable ? onTitulo : undefined} />
          {subtitulo && <div className="font-sans text-xs text-text-secondary">{subtitulo}</div>}
          {!editable && (
            <p className="w-fit rounded-full border border-border px-2.5 py-0.5 font-sans text-[11px] text-text-secondary">
              Solo lectura
            </p>
          )}
        </header>

        {estadoGuardado === 'conflicto' && (
          <div
            role="alert"
            className="flex flex-wrap items-center gap-3 rounded-lg border border-warning/40 bg-warning/10 px-3 py-2 font-sans text-xs text-text-primary"
          >
            <TriangleAlert className="h-4 w-4 text-warning" />
            <span className="min-w-0 flex-1">
              Otra persona guardó cambios mientras escribías. Elige qué versión conservar.
            </span>
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="cursor-pointer rounded-md border border-border px-2.5 py-1 hover:border-border-strong"
            >
              Cargar la nueva
            </button>
            <button
              type="button"
              onClick={() => void conservarMiVersion()}
              className="cursor-pointer rounded-md bg-primary px-2.5 py-1 font-semibold text-primary-foreground"
            >
              Conservar la mía
            </button>
          </div>
        )}
        {
          <>
            {editor && editable && (
              <>
                <Burbuja editor={editor} />
                <DragHandle
                  editor={editor}
                  onNodeChange={({ node, pos }) => {
                    nodoDelAsa.current = node ? { nodo: node, pos } : null;
                  }}
                >
                  <div className="asa-de-bloque" data-tone="dark">
                    <button
                      type="button"
                      aria-label="Insertar un bloque debajo"
                      title="Insertar debajo"
                      onClick={insertarDebajo}
                    >
                      <Plus />
                    </button>
                    <span title="Arrastra para mover" aria-hidden="true">
                      <GripVertical />
                    </span>
                  </div>
                </DragHandle>
              </>
            )}
            <EditorContent editor={editor} />
            {/* Móvil: el formato pegado al teclado (M5 de docs/PLAN-MOVIL.md). */}
            {editable && editor && (
              <BarraDeFormatoMovil editor={editor} onImagen={() => inputImagen.current?.click()} />
            )}
          </>
        }

        <input
          ref={inputImagen}
          type="file"
          accept={FORMATOS.join(',')}
          multiple
          hidden
          onChange={(e) => {
            const archivos = [...(e.target.files ?? [])];
            e.target.value = '';
            void insertarImagenes(archivos);
          }}
        />

        {aviso && (
          <output
            className="fixed bottom-6 left-1/2 z-50 -translate-x-1/2 rounded-lg border border-border bg-surface px-3 py-2 font-sans text-xs text-text-primary shadow-2xl"
            data-tone="dark"
          >
            {aviso}
          </output>
        )}
      </div>
    </Contexto.Provider>
  );
}

/**
 * El título: un campo grande que se guarda solo, sin botón. Enter pasa al
 * cuerpo, como en cualquier editor de documentos.
 */
function Titulo({ valor, onCambio }: { valor: string; onCambio?: (titulo: string) => void }) {
  const [texto, setTexto] = useState(valor);
  const ultimo = useRef(valor);
  useEffect(() => {
    setTexto(valor);
    ultimo.current = valor;
  }, [valor]);

  useEffect(() => {
    if (!onCambio || texto === ultimo.current) return;
    const t = setTimeout(() => {
      ultimo.current = texto;
      onCambio(texto.trim() || 'Sin título');
    }, 700);
    return () => clearTimeout(t);
  }, [texto, onCambio]);

  if (!onCambio) {
    return (
      <h1 className="font-sans text-4xl font-bold tracking-tight text-text-primary">
        {valor || 'Sin título'}
      </h1>
    );
  }
  return (
    <input
      value={texto}
      onChange={(e) => setTexto(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault();
          (document.querySelector('.documento-praxis') as HTMLElement | null)?.focus();
        }
      }}
      maxLength={200}
      placeholder="Sin título"
      aria-label="Título del documento"
      className="w-full bg-transparent font-sans text-4xl font-bold tracking-tight text-text-primary outline-none placeholder:text-text-secondary/60"
    />
  );
}

function EstadoDeGuardado({
  estado,
  editable,
}: {
  estado: 'guardado' | 'pendiente' | 'guardando' | 'conflicto' | 'error';
  editable: boolean;
}) {
  if (!editable) return null;
  if (estado === 'error') {
    return (
      <span className="flex items-center gap-1.5 font-sans text-xs text-warning">
        <CloudOff className="h-3.5 w-3.5" />
        No se pudo guardar · se reintenta
      </span>
    );
  }
  if (estado === 'conflicto') return null;
  const guardando = estado === 'guardando' || estado === 'pendiente';
  return (
    <span className="flex items-center gap-1.5 font-sans text-xs text-text-secondary">
      {guardando && <LoaderCircle className="h-3.5 w-3.5 animate-spin" />}
      {guardando ? 'Guardando…' : 'Guardado'}
    </span>
  );
}

function LineasFantasma() {
  return (
    <div className="flex flex-col gap-3 pt-4" aria-hidden="true">
      {[92, 78, 85, 40].map((ancho) => (
        <span
          key={ancho}
          className="h-3.5 animate-presione rounded bg-white/[0.06]"
          style={{ width: `${ancho}%` }}
        />
      ))}
    </div>
  );
}

function Esqueleto({ titulo }: { titulo: string }) {
  return (
    <div className="flex w-full flex-col gap-4 px-6 pt-10 sm:px-10 lg:px-14">
      <h1 className="font-sans text-4xl font-bold tracking-tight text-text-primary">
        {titulo || 'Sin título'}
      </h1>
      <LineasFantasma />
    </div>
  );
}

function PedirSesion({ alPedirSesion }: { alPedirSesion?: () => void }) {
  useEffect(() => alPedirSesion?.(), [alPedirSesion]);
  return <Aviso titulo="Entra para abrirlo" texto="Este documento necesita que inicies sesión." />;
}

function Aviso({ titulo, texto }: { titulo: string; texto: string }) {
  return (
    <div className="mx-auto flex max-w-md flex-col items-center gap-2 px-6 py-24 text-center">
      <h2 className="font-sans text-xl font-semibold text-text-primary">{titulo}</h2>
      <p className="font-sans text-sm text-text-secondary">{texto}</p>
    </div>
  );
}
