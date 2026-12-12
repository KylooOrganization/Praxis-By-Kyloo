import type { Articulo } from '@/content/ayuda/tipos';
import { ENTIDAD } from './entidad';

const { responsable, razonSocial, domicilio, marca, correoPrivacidad, pais, actualizado } = ENTIDAD;

/**
 * Aviso de privacidad integral de Praxis.
 *
 * Se escribe contra la **Ley Federal de Protección de Datos Personales en
 * Posesión de los Particulares**, que es la que aplica a un servicio operado
 * desde México: identidad del responsable, datos, finalidades primarias y
 * secundarias, transferencias, derechos ARCO y medios para ejercerlos.
 * Describe **lo que el sistema hace de verdad** (proveedores, cookies,
 * retención), así que si cambia un proveedor o una cookie, este texto cambia en
 * el mismo commit.
 *
 * ⚠️ No nombra a la autoridad de protección de datos: ha cambiado de manos y un
 * nombre equivocado en un aviso legal es peor que decir «la autoridad
 * competente».
 */
export const PRIVACIDAD: Articulo = {
  slug: 'privacidad',
  titulo: 'Aviso de privacidad',
  resumen: `Qué datos tratamos, para qué, con quién los compartimos y cómo ejercer tus derechos. Última actualización: ${actualizado}.`,
  categoria: 'Legal',
  bloques: [
    {
      tipo: 'p',
      texto: `Este aviso explica cómo ${responsable} trata tus datos personales cuando usas ${marca}. Forma parte de los [términos y condiciones](/terminos). Si algo no te queda claro, escribe a ${correoPrivacidad}.`,
    },

    { tipo: 'h2', texto: '1. Quién es el responsable' },
    {
      tipo: 'p',
      texto: `${razonSocial ?? responsable} («${marca}», «nosotros») es el responsable del tratamiento de tus datos personales.${
        domicilio ? ` Domicilio: ${domicilio}.` : ''
      } Contacto para asuntos de privacidad: **${correoPrivacidad}**.`,
    },
    {
      tipo: 'p',
      texto:
        'Un matiz importante: cuando tu **organización** usa Praxis para guardar datos de otras personas (clientes, colaboradores…), ella decide qué se guarda y para qué; nosotros lo alojamos y procesamos por su cuenta para prestarle el servicio.',
    },

    { tipo: 'h2', texto: '2. Qué datos recabamos' },
    {
      tipo: 'tabla',
      cabecera: ['Categoría', 'Ejemplos', 'De dónde salen'],
      filas: [
        [
          'Identificación y cuenta',
          'Nombre, correo, foto de perfil, estado de presencia. Praxis **no guarda contraseñas**: entras con Kyloo Accounts o con Google',
          'Tú, al editar tu perfil; Kyloo Accounts o Google nos confirman tu identidad (nombre y correo verificado)',
        ],
        [
          'Contenido de trabajo',
          'Organizaciones, proyectos, tareas, descripciones, comentarios, etiquetas, campos personalizados, documentos y sus versiones, archivos adjuntos, mensajes de chat',
          'Lo que tú y tu equipo escriben o suben',
        ],
        [
          'Pertenencia y permisos',
          'A qué organizaciones y proyectos perteneces, con qué rol, e invitaciones enviadas o recibidas',
          'Quien administra tu organización o proyecto, y tú al aceptar',
        ],
        [
          'Técnicos y de seguridad',
          'Dirección IP, tipo de dispositivo y navegador, fechas y horas de acceso, registros de errores, sesiones activas',
          'Tu navegador o aplicación, automáticamente',
        ],
        [
          'Integraciones',
          'Tokens personales de MCP (guardados con hash, no en claro), su alcance, y la fecha del último uso',
          'Tú, al crearlos y usarlos',
        ],
        ['Comunicaciones', 'Correos de soporte y su contenido', 'Tú, cuando nos escribes'],
      ],
    },

    { tipo: 'h2', texto: '3. Datos sensibles y menores' },
    {
      tipo: 'p',
      texto:
        'No solicitamos datos personales sensibles (salud, origen étnico, creencias, vida sexual, datos biométricos, afiliación sindical, etc.). Praxis tampoco está pensado para guardarlos: **si decides escribirlos o subirlos, lo haces bajo tu responsabilidad** y la de tu organización. Praxis no está dirigido a menores de 18 años y no recabamos sus datos a sabiendas.',
    },

    { tipo: 'h2', texto: '4. Para qué usamos tus datos' },
    { tipo: 'p', texto: '**Finalidades primarias** (necesarias para darte el servicio):' },
    {
      tipo: 'lista',
      items: [
        'Crear y administrar tu cuenta y autenticarte.',
        'Prestar las funciones del producto: proyectos, tableros, sprints, tareas, documentos con versiones, chat, avisos e integraciones.',
        'Enviar correos transaccionales: invitaciones a organizaciones y proyectos y avisos que dependan de tu actividad.',
        'Mantener la seguridad: detectar accesos indebidos y abuso, aplicar límites de uso y prevenir fraude.',
        'Atender soporte, aclaraciones y el ejercicio de tus derechos.',
        'Cumplir obligaciones legales y atender requerimientos de autoridad.',
      ],
    },
    { tipo: 'p', texto: '**Finalidades secundarias** (no necesarias para el servicio):' },
    {
      tipo: 'lista',
      items: [
        'Medir y mejorar el producto con estadísticas de uso **agregadas y sin identificarte**.',
        'Enviarte novedades del producto o encuestas, que puedes dejar de recibir en cualquier momento.',
      ],
    },
    {
      tipo: 'p',
      texto: `Si **no** quieres que usemos tus datos para las finalidades secundarias, escríbenos a ${correoPrivacidad} y lo dejamos de hacer, sin que afecte a tu servicio. No vendemos tus datos ni los usamos para publicidad de terceros.`,
    },

    { tipo: 'h2', texto: '5. Agentes de IA conectados por MCP' },
    {
      tipo: 'lista',
      items: [
        `${marca} **no incluye un asistente de IA propio** y no envía tu contenido a ningún proveedor de modelos por su cuenta.`,
        'Si **tú** conectas un agente (Claude, Cursor, Codex u otro) con un token personal, ese agente lee y escribe en Praxis con tus permisos y puede enviar lo que lea a su propio proveedor. Eso ocurre bajo las condiciones de ese proveedor, no las nuestras: revísalas antes de conectar.',
        'Puedes revocar un token en cualquier momento desde Integraciones y quien administra la organización puede desactivar las integraciones para todos.',
      ],
    },

    { tipo: 'h2', texto: '6. Con quién compartimos tus datos' },
    {
      tipo: 'p',
      texto:
        'Compartimos datos con proveedores que nos ayudan a operar el servicio (**encargados**), solo lo necesario y bajo sus propios compromisos de confidencialidad y seguridad:',
    },
    {
      tipo: 'tabla',
      cabecera: ['Proveedor', 'Para qué', 'Qué recibe'],
      filas: [
        [
          'Railway',
          'Alojamiento de la aplicación y de la base de datos (donde también se guardan los archivos adjuntos)',
          'Todos los datos del servicio, cifrados en tránsito',
        ],
        [
          'Kyloo Accounts',
          'Inicio de sesión con tu cuenta de Kyloo',
          'Tu identidad al iniciar sesión; las credenciales las custodia Kyloo, no Praxis',
        ],
        [
          'Google (Sign-In)',
          'Inicio de sesión con Google',
          'Tu nombre y correo al iniciar sesión',
        ],
        [
          'Resend',
          'Envío de correo transaccional',
          'Tu correo y el contenido del mensaje (por ejemplo, el enlace de una invitación)',
        ],
      ],
    },
    {
      tipo: 'p',
      texto:
        'También podemos comunicar datos: (a) **dentro de tu organización**, a las personas que la administran y a tus compañeros según los permisos (sección 7); (b) a **autoridades** cuando lo exija la ley o una orden judicial; (c) a un **sucesor** si el servicio se fusiona o se vende, con el mismo nivel de protección; y (d) a **agentes que tú conectes** con un token, bajo los alcances que les des.',
    },
    {
      tipo: 'p',
      texto: `Algunos de estos proveedores están fuera de ${pais} (por ejemplo, en Estados Unidos o la Unión Europea), por lo que tus datos pueden **transferirse y procesarse internacionalmente**. Al usar el servicio consientes estas transferencias, que son necesarias para prestarlo, y procuramos que el receptor ofrezca garantías de protección adecuadas.`,
    },

    { tipo: 'h2', texto: '7. Quién ve tus datos dentro de Praxis' },
    {
      tipo: 'lista',
      items: [
        '**Tus compañeros de proyecto** ven lo que publicas en él (tareas, comentarios, documentos, chat) y tu nombre, foto y estado de presencia.',
        '**Quienes administran tu organización** (propietario y administradores) ven a sus miembros, sus roles y todos sus proyectos, y gestionan las invitaciones.',
        '**Los chats privados** los ven solo sus participantes; aun así están alojados en nuestros servidores y pueden consultarse si una autoridad competente lo exige o para investigar un abuso grave.',
        '**El personal de la plataforma** con rol de administración puede ver el listado de cuentas y organizaciones, suspender cuentas y eliminar organizaciones para operar el servicio y la seguridad. No leemos tu contenido sin causa justificada (soporte que pides, abuso, orden legal).',
        'Los **documentos compartidos por enlace** los ve cualquiera que tenga ese enlace, con el nivel que hayas elegido.',
      ],
    },

    { tipo: 'h2', texto: '8. Cookies y tecnologías similares' },
    {
      tipo: 'p',
      texto:
        'Usamos cookies y almacenamiento local **funcionales**, necesarios para que la aplicación funcione y recuerde tus preferencias. **No usamos cookies de publicidad ni herramientas de analítica o rastreo de terceros.**',
    },
    {
      tipo: 'tabla',
      cabecera: ['Cookie', 'Para qué', 'Duración'],
      filas: [
        [
          '`praxis_session`',
          'Mantener tu sesión iniciada (httpOnly: el JavaScript de la página no puede leerla)',
          'Hasta 30 días, o hasta que cierres sesión',
        ],
        ['`praxis_org`', 'Recordar tu organización activa', 'Persistente'],
        [
          '`praxis_theme`, `praxis_sidebar*`, `praxis_nav_compactados`, `praxis_ultimo_chat`, `praxis_hilos_*`',
          'Preferencias de interfaz: tema, barra lateral, último chat, hilos vistos',
          'Persistente',
        ],
      ],
    },
    {
      tipo: 'p',
      texto:
        'La aplicación instalada (PWA) guarda en tu dispositivo una **copia de lo ya leído** para abrir más rápido. Puedes bloquear las cookies desde tu navegador, pero la sesión no funcionará sin las técnicas.',
    },

    { tipo: 'h2', texto: '9. Cuánto tiempo conservamos tus datos' },
    {
      tipo: 'lista',
      items: [
        '**Mientras tu cuenta exista**, conservamos los datos necesarios para el servicio.',
        '**Si eliminas tu cuenta**, se borran tu perfil, tu correo, tus sesiones y tus tokens. Las **organizaciones de las que eres propietario se eliminan con todo su contenido**. Lo que aportaste a organizaciones ajenas (tareas, comentarios, documentos, mensajes) puede permanecer para que ese equipo no pierda su trabajo, **sin un perfil asociado**. Si quieres que se borre algo concreto, pídelo antes o escríbenos y lo eliminamos.',
        '**Registros técnicos y de seguridad**: se conservan por un periodo limitado y se eliminan o anonimizan después.',
        'Cuando un proyecto o una organización se eliminan, se elimina su contenido; no se puede deshacer. No hacemos copias de seguridad programadas por persona, así que no podemos restaurar lo borrado.',
        'Las invitaciones caducan solas y las sesiones, a los 30 días.',
      ],
    },

    {
      tipo: 'h2',
      texto: '10. Tus derechos: acceso, rectificación, cancelación y oposición (ARCO)',
    },
    { tipo: 'p', texto: 'Tienes derecho a:' },
    {
      tipo: 'lista',
      items: [
        '**Acceder** a los datos que tenemos sobre ti y a conocer cómo los tratamos.',
        '**Rectificarlos** si son inexactos o están incompletos (la mayoría puedes editarlos tú en tu perfil).',
        '**Cancelarlos** cuando ya no sean necesarios, y que dejemos de tratarlos. Puedes eliminar tu cuenta desde tu perfil.',
        '**Oponerte** al tratamiento para ciertas finalidades, en especial las secundarias.',
        '**Revocar tu consentimiento** y **limitar el uso o la divulgación** de tus datos.',
      ],
    },
    {
      tipo: 'pasos',
      items: [
        `Escribe a **${correoPrivacidad}** desde el correo de tu cuenta con el asunto «Derechos ARCO».`,
        'Indica tu nombre, qué derecho ejerces y sobre qué datos, y una forma de contactarte. Acredita tu identidad: el propio correo de la cuenta suele bastar, y podemos pedirte un dato más.',
        'Te responderemos en un plazo máximo de **20 días hábiles** y, si procede, lo haremos efectivo en los **15 días hábiles** siguientes. Puede haber excepciones legales; si es el caso, te lo explicaremos.',
      ],
    },
    {
      tipo: 'p',
      texto:
        'Si sientes que tu derecho no fue atendido, puedes acudir a la autoridad competente en materia de protección de datos personales. Si resides fuera de México, puedes tener derechos adicionales según tu ley local; atenderemos esas solicitudes por el mismo canal.',
    },

    { tipo: 'h2', texto: '11. Cómo protegemos tus datos' },
    {
      tipo: 'lista',
      items: [
        'Las comunicaciones viajan cifradas (HTTPS).',
        'No guardamos contraseñas: el acceso lo resuelven Kyloo Accounts y Google. Los tokens personales se guardan solo como hash.',
        'La sesión vive en una cookie httpOnly, nunca en el almacenamiento accesible por JavaScript.',
        'Permisos por organización, proyecto y rol, comprobados en el servidor en cada petición.',
        'Acceso interno restringido a quien lo necesita para operar el servicio.',
      ],
    },
    {
      tipo: 'p',
      texto:
        'Ningún sistema es infalible. Si ocurre una vulneración que afecte de forma significativa tus derechos, te lo comunicaremos sin dilación para que puedas tomar medidas.',
    },

    { tipo: 'h2', texto: '12. Cambios a este aviso' },
    {
      tipo: 'p',
      texto:
        'Podemos modificar este aviso por cambios legales, de proveedores o del producto. Publicaremos la versión nueva aquí, con su fecha, y si el cambio afecta de forma importante a tus datos te lo avisaremos dentro de la aplicación o por correo.',
    },

    { tipo: 'h2', texto: '13. Contacto' },
    {
      tipo: 'p',
      texto: `Privacidad y derechos ARCO: **${correoPrivacidad}**. Versión vigente: ${actualizado}.`,
    },
  ],
};
