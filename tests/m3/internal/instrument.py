"""Insert passive probes in an extracted PipeWire 1.6.12 tree only."""

from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
assert root.name == "pipewire-1.6.12" and root.parent == Path("target/pw-lab").resolve()


def patch(unit, path, pairs):
    f = root / path
    s = f.read_text()
    assert "events.h" not in s
    # Keep upstream feature macros and system headers first.
    pos = s.index("\n", s.rindex("#include "))
    s = (
        s[:pos]
        + f'\n#define UNIT "{unit}"\n#include "{Path(__file__).resolve().with_name("events.h")}"\n'
        + s[pos:]
    )
    for token, insert in pairs:
        assert s.count(token) == 1, token
        s = s.replace(token, insert)
    f.write_text(s)


def after(code, more):
    return code, code + "\n" + more


def before(code, more):
    return code, more + "\n" + code


patch(
    "filter",
    "src/pipewire/filter.c",
    [
        before(
            "static int impl_node_process(void *object)",
            """
#define QDEPTH(q) ((q).ring.writeindex - (q).ring.readindex)
#define QS(p) QDEPTH((p)->queued), QDEPTH((p)->dequeued)
#define FS(tag) log_edge(tag, impl->this.node->rt.position->clock.position, p->direction, \\
 io ? (uint32_t)io->status : UINT32_MAX, io ? io->buffer_id : UINT32_MAX, QS(p))
""",
        ),
        before(
            "if (SPA_UNLIKELY(io == NULL ||\n\t\t    io->buffer_id >= p->n_buffers))",
            "FS(1);",
        ),
        before("if (SPA_UNLIKELY(io == NULL))\n\t\t\tcontinue;", "FS(2);"),
        after(
            'pw_log_trace_fp("%p: pop %d %p", impl, b->id, io);',
            "log_edge(3,impl->this.node->rt.position->clock.position,b->id,QS(p),0,0);",
        ),
        after(
            "SPA_FLAG_SET(b->flags, BUFFER_FLAG_DEQUEUED);",
            "log_edge(4,p->direction,b->id,QS(p),0,0);",
        ),
        before(
            "return push_queue(p, &p->queued, b);",
            "log_edge(5,p->direction,b->id,QS(p),0,0);",
        ),
        after(
            "port->io = NULL;",
            "log_edge(6,direction,port_id,port->io!=NULL,port->n_buffers,0,0);",
        ),
    ],
)
patch(
    "port",
    "src/pipewire/impl-port.c",
    [
        after(
            "mix->rt.active = true;",
            "log_edge(10,this->node->info.id,this->direction,mix->port.port_id,0,0,0);",
        ),
        after(
            "this->rt.added = true;",
            "log_edge(11,this->node->info.id,this->direction,0,0,0,0);",
        ),
        before(
            "*mix->io[cycle] = *io;",
            "log_edge(12,this->node->rt.position->clock.position,io->status,io->buffer_id,mix->io[cycle]->status,mix->io[cycle]->buffer_id,mix->port.port_id);",
        ),
        before(
            "if (mio->status != SPA_STATUS_HAVE_DATA) {",
            "log_edge(13,this->node->rt.position->clock.position,io->status,buffer_id,mio->status,mio->buffer_id,mix->port.port_id);",
        ),
    ],
)
patch(
    "node",
    "src/pipewire/impl-node.c",
    [
        after(
            "t->active = true;",
            "log_edge(20,node->info.id,t->id,state->required,state->pending,node->exported,node->async);",
        ),
        before(
            "pw_node_activation_state_reset(&ta->state[0]);",
            "log_edge(21,driver->info.id,id,ta->state[0].required,ta->state[0].pending,ta->status,ta->active_driver_id);",
        ),
        after(
            "a->awake_time = nsec;",
            "log_edge(22,this->rt.position->clock.position,this->info.id,this->rt.prepared,a->state[0].required,a->state[0].pending,0);",
        ),
        (
            "ta->trigger(ta, nsec);",
            "{ log_edge(23,node->info.id,ta->id,ta->activation->state[0].required,ta->activation->state[0].pending,ta->activation->status,0); ta->trigger(ta,nsec); }",
        ),
    ],
)
patch(
    "mix",
    "spa/plugins/audiomixer/mixer-dsp.c",
    [
        before(
            "if (SPA_UNLIKELY(outio->status == SPA_STATUS_HAVE_DATA))",
            "log_edge(30,this->position->clock.position,outio->status,outio->buffer_id,cycle,0,0);",
        ),
        before(
            "if (inio->buffer_id >= inport->n_buffers ||",
            "log_edge(31,this->position->clock.position,inio->status,inio->buffer_id,inport->id,inport->n_buffers,0);",
        ),
        after(
            "outio->buffer_id = outb->id;",
            "log_edge(32,this->position->clock.position,outb->id,n_buffers,0,0,0);",
        ),
    ],
)
