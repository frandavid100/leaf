# Usar Leaf

Leaf crea y edita documentos con GTK4/libadwaita y el motor WordCraft.
Es una aplicación experimental: prueba con copias y comprueba los guardados
importantes en otro editor. [Instalación Flatpak](../packaging/INSTALL.md).

## Documentos y guardado

- El menú principal del panel lateral abre documentos y muestra los recientes. También
  contiene pestaña/ventana nueva, todas las pestañas, preferencias y ayuda.
- Arrastra una pestaña fuera de la ventana para convertirla en otra ventana, o usa el
  botón derecho sobre ella para moverla, duplicarla o cerrarla. Ctrl+Q cierra Leaf y
  pregunta antes por los cambios sin guardar.
- Ctrl+O abre; Ctrl+N/Ctrl+T crean otra pestaña; Ctrl+Mayús+N crea otra ventana;
  Ctrl+W cierra la pestaña. Los documentos conservan sus estados independientes.
  Se pueden elegir varios archivos a la vez. Si un archivo ya está abierto, Leaf
  muestra su pestaña, aunque lo abras desde Archivos.
- Ctrl+Retroceso y Ctrl+Supr borran una palabra; Ctrl+↑ y Ctrl+↓ cambian de párrafo;
  Ctrl+Intro inserta un salto de página. Recuento de palabras, en Herramientas,
  dentro del menú del documento, o con Ctrl+Mayús+G, cuenta el documento y la selección.
- Al volver a abrir un documento, el cursor queda donde estaba al cerrarlo; Vaciar
  documentos recientes también borra esos sitios. Ctrl+Mayús+T reabre la última pestaña
  cerrada. Arrastrar un documento a la ventana lo abre.
- F3 y Ctrl+Mayús+F3 van al resultado siguiente y anterior, también con la búsqueda
  cerrada. Justo después de ir a un resultado, Mayús+F3 también vuelve al anterior.
  Ctrl+G va a una página por su número.
- Los archivos .txt se abren como documento nuevo: al guardar, Leaf propone un DOCX y
  no cambia el texto original.
- F4 repite el último formato, símbolo o fecha. Ctrl+Alt+1 a Ctrl+Alt+6 ponen Título 1 a
  Título 6. Ctrl+Alt+- escribe una raya (—) y, con Mayús, una semirraya (–).
- En textos en español, las comillas que se teclean pasan a ser «» y, dentro de ellas, “”.
  Se desactiva en Preferencias. Allí están también tus propias sustituciones, como «tb»
  por «también», y el diccionario personal, donde se borran las palabras añadidas por error.
- Limpiar texto, en Herramientas del menú del documento, quita espacios de más y párrafos vacíos de lo
  seleccionado o de todo el texto. Revisión permite aceptar o rechazar todos los cambios, y
  muestra lo que se escribe sobre otro texto como una sola sustitución.
- Elementos › Nota tiene insertar, editar y las opciones de las notas, y cambia las notas al pie en
  notas al final y al revés.
  Propiedades del documento puede dividir palabras al final de la línea.
- El menú del documento tiene un apartado Archivo: cambiar el nombre, abrir la carpeta,
  duplicar en otra pestaña, guardar como plantilla y proteger con contraseña. La contraseña se aplica al guardar y no se puede
  recuperar. Exportar, en el mismo menú, crea un PDF o una copia en RTF, Markdown, página web o
  texto; el formato se elige en su ventana. En Guardar como, un nombre que acabe en
  .html o .txt también crea una copia. Leaf abre esos formatos y los archivos .doc antiguos de Word
  como documento nuevo: se guardan en otro formato y el original no cambia.
- Los archivos Markdown y RTF se guardan en el mismo archivo, y también están en Guardar como.
  Si el formato no admite algo del documento, como las imágenes en Markdown, Leaf dice qué es
  antes de guardar y propone guardarlo como documento de Word. El guardado automático no quita
  nada sin preguntar.
- Herramientas › Comparar con una versión anterior muestra en otra pestaña lo que ha
  cambiado, para aceptarlo o rechazarlo. No modifica ninguno de los dos documentos.
- Cuadro de texto o forma, en la barra inferior o en su desplegable, añade cuadros, flechas, líneas, rectángulos y
  elipses. Se mueven y cambian de tamaño con el ratón; un cuadro de texto se agarra por el
  borde. Con el botón derecho se cambian el color, el contorno, el giro y el ajuste del texto.
- Orden, en el menú de una imagen flotante o de una forma, la pone delante o detrás de las demás.
  Con Mayús y clic se seleccionan varias, para moverlas o borrarlas a la vez, o para juntarlas con
  Agrupar; Desagrupar las vuelve a separar. Las imágenes en línea con el texto tienen que ser
  flotantes antes.
- Tabla › Datos ordena y calcula sumas y medias, y Tabla › Tabla la convierte en texto. Con
  texto seleccionado, el mismo menú hace lo contrario.
- Configurar página › Fondo de página pone color o una marca de agua. El desplegable de zoom ofrece la página
  entera y dos páginas. Recuento de palabras puede dejar el contador siempre a la vista.
- La barra inferior o su desplegable incluye Símbolos y emojis (Ctrl+.). Más opciones de elementos tiene, en Fecha y datos, Fecha y hora (Alt+Mayús+D), que escribe
  la fecha de hoy en el idioma del texto. Con el botón derecho sobre una imagen, Guardar
  imagen como la guarda en un archivo, sin el recorte ni los efectos del documento.
- Guardar como plantilla crea una copia .dotx. Al exportar a PDF se pueden elegir algunas
  páginas, por ejemplo 1-3,5. F11 pone la ventana a pantalla completa; acerca el puntero
  arriba o abajo para ver las barras.
- Preferencias › Documentos nuevos permite elegir el idioma, el tipo de letra y el tamaño.
  El papel es A4 o Carta según la región del equipo.
- Tab escribe un tabulador y, al principio de un elemento de lista, baja un nivel;
  Mayús+Tab hace lo contrario. En las listas que vienen de un estilo de Word, como «List
  Bullet», toma el punto del nivel siguiente sin separarse de los demás elementos. F6 sale del documento con el teclado. Re Pág y Av Pág
  mueven el cursor lo que se ve en la ventana. Alt+Mayús+↑ y Alt+Mayús+↓ mueven el párrafo.
- Ctrl+Mayús+Espacio inserta un espacio que no se separa al final de la línea. Mayús+F3
  alterna minúsculas, mayúsculas e iniciales. Ctrl+Mayús+X tacha; Ctrl+Mayús+P y
  Ctrl+Mayús+B ponen superíndice y subíndice; Ctrl+Mayús+K crea una lista numerada;
  Ctrl+1, Ctrl+5 y Ctrl+2 ponen interlineado sencillo, de 1,5 y doble.
- Preferencias › Correcciones al escribir permite desactivar cada corrección por separado: comillas
  curvas, mayúsculas, listas, erratas y símbolos, y enlaces.
- El menú de tres puntos corresponde al documento: Guardar, Guardar como, Exportar, imprimir,
  deshacer y rehacer, Configurar página y Propiedades del documento, zoom y los modos
  Editar/Sugerir. Los elementos están en la barra inferior.
- Ctrl+S guarda y Ctrl+Mayús+S abre Guardar como, donde se elige DOCX u ODT en una lista. Un documento abierto se guarda sobre su archivo; un documento
  nuevo pide su destino la primera vez. Guardar como elige otra copia. Al cerrar con cambios se
  puede cancelar, descartar o guardar. El punto junto al nombre indica cambios sin guardar
  y debajo aparece la carpeta. Si no se puede guardar, Leaf explica el motivo y ofrece otro sitio.
- Un aviso sobre el documento dice si el archivo es de solo lectura o si faltan tipos de letra.
- Exportar a PDF es independiente del archivo editable y no cambia su destino
  ni historial. Imprimir está en el menú y en Ctrl+P.

Leaf mantiene siempre una copia de recuperación. Con Preferencias › Guardar
automáticamente se escribe además en el propio archivo, y eso puede modificar el
original abierto: actívalo conscientemente. En cada ventana o
pestaña nueva, el panel Inicio ofrece primero los documentos por recuperar,
después las plantillas y al final el historial: los mismos documentos que Abrir
reciente, con su primera página. Los que tienen contraseña muestran un candado, y
los que no se han abierto desde que existe el historial, el icono de su tipo. Vaciar
documentos recientes borra también esas imágenes. El folio permanece en su posición normal. Escribir cambia
el panel a Navegación; al borrar todo el contenido reaparece Inicio. Una imagen o
tabla sigue contando como contenido. Inicio oculta las pestañas inferiores del
panel, que vuelven con la navegación habitual. Cada recuperación tiene su botón
para descartarla, con confirmación antes del borrado permanente. Al elegir una
recuperación se abre como documento nuevo con cambios por guardar. El botón de la
carpeta de plantillas abre su ubicación en el gestor de archivos, incluso si está
vacía. Cancelar o fallar una operación conserva los cambios.

Puedes guardar cualquier documento en ODT sin perder nada al volver a abrirlo en Leaf:
lo que ese formato no sabe expresar, como algunos campos o efectos, va en una copia dentro del
archivo. Otras aplicaciones no muestran esa parte, y si guardan el archivo desaparece.
Cuando ocurre, un botón en la cabecera dice qué partes solo se ven en Leaf. Para
compartir un documento así, usa DOCX. Si el ODT viene de otra aplicación y tiene partes
que Leaf no muestra por completo, el mismo botón avisa antes de que las cambies.

Si una imagen de un DOCX solo está enlazada a otro archivo, Leaf muestra un recuadro
gris en su lugar: nunca abre ni descarga ese archivo. Al guardar como DOCX conserva
el enlace; en ODT solo lo conserva Leaf.

## Edición e interfaz

Escritura Unicode, selección con ratón/teclado, copiar/cortar/pegar y deshacer/rehacer.
Intro crea párrafo; Mayús+Intro, salto de línea. El portapapeles dentro de Leaf
conserva texto enriquecido, tablas e imágenes; el texto externo también se admite.

Deshacer/Rehacer están a la izquierda de la cabecera y en el menú del documento. La barra
inferior reúne Estilo → Texto → Párrafo → Elementos, con separadores entre grupos. Cada
herramienta tiene una de tres posiciones, que se elige en Personalizar la barra:

- **Siempre en la barra**: no se quita nunca. Si falta sitio, la barra se desplaza con la
  rueda, el dedo o el panel táctil.
- **Si hay sitio**: cuando no cabe, pasa al desplegable del final de la barra.
- **En más opciones**: para lo que se usa muy poco.

El desplegable tiene una sección de texto, otra de párrafo y otra de elementos, cada una con
sus Más opciones. Con una imagen seleccionada o el cursor en una tabla, la barra añade las
herramientas para ellas. Los botones de alineación mueven también la imagen seleccionada.
Los desplegables comparten cabecera, vuelta atrás y chincheta: fijar mantiene el panel
abierto, y abrir otro sustituye al anterior. En ventanas
estrechas los paneles se abren abajo.
El clic derecho abre opciones nativas de texto, tablas o imágenes; sus páginas
de formato quedan contenidas en el menú contextual.

Cada botón de Deshacer/Rehacer tiene una flecha para abrir su historial. Elegir una fila inferior recorre todos
los pasos hasta ella. Solo la primera muestra Ctrl+Z o Ctrl+Mayús+Z. Si no hay
nada que rehacer, el cuerpo de Rehacer puede mostrar «Repetir última acción»:
aplica el último formato de texto/párrafo admitido al destino actual. Por ejemplo,
aplica 14 pt a otro fragmento seleccionado. Escritura, archivos y operaciones
estructurales no se repiten; un cambio nuevo conserva las reglas normales de
invalidación de Rehacer.

La regla es transitoria: aparece al acercar el puntero a los bordes visibles de
la página; Ctrl+Alt+R permite enfocarla con el teclado. Sus números tienen más
contraste y los arrastres de márgenes, sangrías y tabulaciones usan un imán de
0,5 cm (un octavo de pulgada donde se usan pulgadas), medido desde el origen correspondiente. La vista previa y el valor
confirmado coinciden; Escape cancela y cada gesto admite Deshacer. Los valores
numéricos o importados no se redondean. Con foco en la regla, Arriba/Abajo eligen
marcador, Izquierda/Derecha lo ajustan (Mayús: 10 pt), Insertar añade tabulación,
Suprimir la elimina y Escape vuelve al texto.

Estilo muestra los estilos del documento con búsqueda, aplicación y gestión.
Párrafo reúne alineación, listas, sangría, interlineado, bordes/sombreado y letra capital en filas con nombre y valor actual.
Texto conserva fuente y tamaño editables, opciones y vistas previas. Negrita, cursiva y otros interruptores usan casillas nativas: un estado mixto se activa para toda la selección al pulsarlo. Las flechas abren opciones internas con vuelta atrás; los botones de reaplicar usan el último ajuste aplicado de esa propiedad. Leer otra selección o cancelar no cambia ese recuerdo. Idioma muestra «Predeterminado» junto al idioma efectivo heredado. Los valores válidos de formato se aplican directamente. Los controles principales de los paneles
fijados siguen la selección y muestran valores mixtos. El editor de columnas, en Configurar página, se
sincroniza al cambiar de sección. Texto también contiene formato e idioma. Las opciones avanzadas están
un nivel dentro de sus paneles. Columnas admite el alcance que ofrece su editor.
También hay [fallos visuales comunicados](TEST_RESULTS.md) con anchuras desiguales
y separadores al aplicar columnas a texto seleccionado. La conservación de sus
propiedades en DOCX no garantiza que esa disposición se dibuje correctamente.

## Marcadores y comentarios

Se añaden desde Elementos o el clic derecho. Los marcadores aparecen bajo su título en Navegación; Revisión reúne comentarios, correcciones y cambios sugeridos, con filtros y una burbuja por hilo. Pulsa un marcador o «Ir al comentario» para
seleccionar su texto. Clicar el texto anclado abre Revisión y resalta sus hilos.
Preferencias permite configurar la identidad de nuevos comentarios y revisiones;
no cambia los autores existentes. Los marcadores requieren un nombre
único de hasta 40 caracteres, empezando por letra, sin espacios.

En cada comentario puedes responder; su menú permite editar, resolver/reabrir o
eliminar. Al eliminar un comentario se borran sus respuestas, y el aviso ofrece Deshacer. Deshacer y
rehacer conservan el historial. Ctrl+Mayús+F5 añade marcador; Ctrl+Alt+M añade
comentario; Ctrl+Intro envía el comentario y Escape cancela el diálogo.

Los comentarios y los marcadores se guardan tanto en DOCX como en ODT. [Alcance](BOOKMARKS_COMMENTS.md).

## Ortografía y gramática

F7 abre las correcciones en Revisión. Cada tarjeta permite seleccionar el texto,
aplicar la propuesta disponible o ignorar solo esa aparición. El menú de la
corrección conserva otras sugerencias, Ignorar todas y Añadir al diccionario.
Una edición invalida los destinos anteriores antes de volver a comprobar.
La ortografía requiere un diccionario compatible para el idioma del texto;
la gramática utiliza las reglas disponibles para ese idioma.
La preferencia de revisión mientras se escribe establece el valor de documentos
nuevos; un documento ya abierto conserva el suyo.

En **Texto → Idioma → Ajustes de diccionarios…** puedes elegir una carpeta con
parejas Hunspell `.aff`/`.dic`, actualizar sus archivos, dejar de usarla o importar
archivos. En Flatpak, el selector concede acceso a la carpeta elegida. Los
diccionarios incluidos y las importaciones siguen disponibles; el idioma del
documento y el de los menús son independientes. Los idiomas sin archivos de
diccionario aparecen atenuados en la lista. La compatibilidad de los archivos se
comprueba al utilizar ese idioma.
[Prueba de la candidata](../tests/fixtures/dictionary84/README.md).

## Cambios sugeridos

El modo Sugerir registra las nuevas ediciones; Editar vuelve a la edición normal.
Revisión muestra las propuestas existentes en ambos modos, con Aceptar/Rechazar
y Deshacer/Rehacer. Resolver un comentario es independiente de aceptar cambios.
Los filtros Todos, Correcciones, Cambios y Comentarios no modifican el documento.
Cada cambio se acepta o rechaza solo, también los de formato y los de encabezados, notas y
cuadros de texto. «Marcar los cambios en el texto» quita las marcas de la página para leer cómo
quedaría con todos los cambios aceptados, sin cambiar el documento.
Word no admite comentarios dentro de notas, cuadros de texto ni encabezados. El que escribas en una
nota o un cuadro de texto queda en su marca del texto; en un encabezado, Leaf avisa.

## Navegar y buscar

El panel lateral tiene tres vistas: Páginas, Estructura y Revisión; la búsqueda es temporal. F9 muestra u oculta
el panel. Estructura permite filtrar por tipo de elemento y mantiene los títulos
y secciones como contexto. Las imágenes y tablas muestran su leyenda cuando
está disponible; la leyenda también tiene una entrada diferenciada debajo.
Seleccionar una tabla activa esa tabla, y seleccionar una imagen activa la imagen.
Navegación integra los marcadores bajo su título y los oculta al plegar la sección;
los anteriores al primer título se muestran al principio. Cada hilo de comentarios comparte una burbuja con
separadores entre mensajes. La lupa activa
la búsqueda (Ctrl+F); Ctrl+H muestra reemplazo. Las opciones incluyen distinguir
mayúsculas y reemplazar. Cada resultado muestra contexto y página; se puede
reemplazar uno o todos. La consulta se conserva al cerrar y se actualiza al abrirla.

Las páginas usan desplazamiento continuo y disposición doble cuando caben al
zoom actual. El zoom es un solo desplegable en el menú del documento, con − y +, ajustar al ancho y los
porcentajes.
La apariencia de páginas y miniaturas sigue el modo claro/oscuro de GNOME.

## Insertar y configurar

Cada elemento tiene un solo menú, para insertarlo y para cambiarlo, y todos se pueden poner en
la barra: imagen, tabla, cuadro de texto o forma, enlace, comentario, salto, símbolos, nota,
encabezado y pie, índice de contenidos, marcador, ecuación, fecha y datos, y otro documento. Lo que
no se puede usar donde está el cursor aparece en gris. Imagen y Tabla tienen un submenú por
tema, como Tamaño o Filas y columnas, y las opciones de insertar siempre abajo. Con el botón derecho se abre lo propio de lo que hay bajo el puntero. Tab/Mayús+Tab recorren celdas y Tab al final puede
añadir una fila. Los campos automáticos incluyen página, total, autor, título,
nombre de archivo, fecha y hora. Fecha/hora no se recalculan al teclear texto.

Encabezados y pies se editan directamente en la página; clicar fuera de su zona o
pulsar Escape vuelve al cuerpo. El número de página se inserta en la posición
actual y conserva su alineación; el diálogo permite añadir el total de páginas.
Ancho y alto del papel solo se editan cuando se elige tamaño Personalizado.
**Propiedades del documento** permite editar título, asunto, autor,
palabras clave y categoría. Aplicar confirma todos los cambios; Cancelar los descarta.
El autor del documento no cambia la identidad usada en nuevos comentarios. En un
ODT, la categoría solo la ve Leaf.
**Configurar página** reúne papel, orientación, márgenes y opciones por sección:
variantes, distancias, vínculos y numeración. [Uso y límites de encabezados](HEADERS_FOOTERS.md)
y [opciones de página/idioma](PAGE_OPTIONS_PROOFING.md).

F7 abre la revisión local de ortografía/gramática. Hay herramientas inglesas y
diccionarios españoles incluidos; otros idiomas pueden carecer de diccionario.
Texto → Idioma del texto permite aplicar idioma o excluir revisión.

## Acceso y comprobación

F6/Mayús+F6 cambian entre documento, panel y formato; F10 abre el menú principal.
La ayuda y los atajos del teclado están en el menú principal. Orca dispone de
acceso inicial al texto normal, cursor y selección; no implica semántica completa
de tablas, imágenes o campos. [Alcance de accesibilidad](ACCESSIBLE_DOCUMENT_TEXT.md).

La fidelidad de archivos complejos, fuentes y paginación necesita más muestras.
[Guía para probar copias](TESTING.md) · [Estado y límites](../PROJECT_STATUS.md).
Los tests automáticos no sustituyen la experiencia humana en cada entorno.

Para modificar el programa: [arquitectura](ARCHITECTURE.md), [contribuir](../CONTRIBUTING.md)
y [continuar en otra conversación](CONTINUING.md). El [historial](history/README.md)
conserva las versiones anteriores de esta guía y del plan de desarrollo.

Ctrl+Mayús+A quita la selección. El menú principal permite seguir el tema del sistema o elegir claro/oscuro. El
menú de documento reúne zoom y modo Edición/Revisión. Revisión registra los
cambios posteriores; cambiar de modo conserva las revisiones existentes y es
independiente de la revisión ortográfica.

## Enlaces y selección de párrafos

Ctrl+K crea un enlace sobre la selección o inserta texto y destino donde está el
caret. Dentro de un enlace abre su destino completo; también se puede editar
desde el clic derecho sin seleccionar todo el texto. Pasar el ratón muestra la
dirección y el gesto Ctrl+clic. Cancelar conserva el contenido; confirmar se
puede deshacer. Tras triple clic, arrastrar amplía la selección por párrafos.

## Notas al pie, índices y referencias

Elementos → Nota → Insertar nota al pie (Ctrl+Alt+F) crea una nota numerada y lleva el cursor a su
texto. Clica su número para ir desde el cuerpo a la nota o desde la nota a la
referencia. Alt+Intro ofrece la misma navegación con teclado. La numeración,
el formato y los reinicios están en Propiedades del documento o de la sección;
los controles que no cambias conservan la configuración heredada.

Índice de contenidos crea un índice de los títulos. El diálogo
permite elegir niveles, números de página y enlaces. Clic derecho sobre el
índice → Editar índice de contenidos cambia ese mismo índice y conserva las
opciones importadas que no modificas. Las referencias y el índice se actualizan
automáticamente tras editar y antes de guardar, exportar PDF o imprimir.
Un documento puede tener varios índices: crear otro no cambia el que ya hay, y cada uno
se edita por separado. Los que trae un documento, también los de figuras y tablas, y los
que añadas después del primero no cambian solos, salvo sus números de página: clic derecho
sobre cualquiera, o Índice de contenidos → Actualizar índices, los rehace todos, cada uno con sus opciones.

Selecciona una imagen y activa **Mostrar leyenda** en Imagen → Texto.
Para una tabla, coloca el cursor en ella y usa Tabla → Texto.
La etiqueta y numeración aparecen directamente debajo; escribe allí la descripción.
Desactivarla oculta la leyenda y conserva su texto para recuperarlo al
reactivarla. Puedes deshacer estos cambios. Al pasar el ratón por el objeto o su
leyenda, o situar el cursor en esta, un fondo tenue indica su relación. Esta ayuda
visual no aparece en el PDF. Las leyendas numeradas requieren objetos en
el cuerpo del documento; las leyendas importadas sin una asociación reconocible
siguen siendo texto editable.
Enlace permite elegir una URL o un título, marcador, figura o tabla
del documento. Ctrl+clic sigue las referencias internas.

En Imagen → Posición, Ajuste del texto coloca la imagen en línea con el texto, con el texto
alrededor, con texto arriba y abajo, detrás o delante. Los botones de alineación
de la barra la ponen a la izquierda, en el centro o a la derecha sin cambiar ese ajuste ni
su altura en la página. También puedes ajustar el espacio y elegir si la imagen se mueve con el texto.
Los lectores de pantalla leen el texto alternativo en el lugar de la imagen, avisan si
falta y no mencionan las imágenes marcadas como decorativas.
Arrastra la imagen para moverla. Una imagen detrás del texto se selecciona donde no hay
letras encima.
Sustituir imagen conserva el lugar, la leyenda y el texto alternativo. Si la imagen nueva
tiene otras proporciones, Leaf te pregunta qué hacer con el tamaño; ninguna opción la deforma.
Imagen → Borde permite elegir línea continua, discontinua, punteada o doble,
su grosor y su color; Sin borde la quita. El borde no se vuelve transparente con la imagen.
En Imagen → Aspecto, Transparencia va de 0 (opaca) a 100 % (invisible). Ninguno de los dos modifica el
archivo de la imagen: puedes cambiarlos o quitarlos al volver a abrir el DOCX. ODT
los conserva solo para Leaf.
Los ocho tiradores cambian su tamaño; las esquinas conservan las proporciones y
los bordes cambian una dimensión. La vista previa muestra el contenido y puede
pasar entre páginas o desplazar el documento. Esc cancela; cada gesto se deshace
en un paso. Si el motor no puede colocar una imagen flotante en la página de un
salto manual, Leaf rechaza el movimiento y conserva su posición original.

Ecuación (Alt+=) abre el editor básico UnicodeMath. Admite fracciones,
superíndices/subíndices, raíces y letras griegas. Doble clic o el menú contextual
edita una ecuación existente. No interpreta comandos LaTeX. Las ecuaciones
importadas demasiado complejas para este editor conservan su estructura sin
permitir una edición que la pierda.

En ODT, otras aplicaciones pueden no mostrar algunas de estas estructuras. Ajustar al ancho adapta cada
sección a su papel; un porcentaje explícito mantiene la misma escala entre
secciones. Páginas muestra la miniatura activa con su posición física y el total;
redibujar el documento no interrumpe una consulta manual de otras miniaturas.
