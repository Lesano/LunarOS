//! Ajudantes sempre prontos a pintar: criá-los a cada quadro custava tempo.

use std::sync::{Arc, Condvar, Mutex};

type Job = *const (dyn Fn() + Sync);

struct State {
    /// Muda a cada trabalho novo
    round: u64,
    job: Option<Job>,
    left: usize,
}
/// O ponteiro só é usado enquanto `run` espera, e aí o trabalho está vivo.
unsafe impl Send for State {}

struct Shared {
    state: Mutex<State>,
    go: Condvar,
    done: Condvar,
}

pub struct Pool {
    shared: Arc<Shared>,
    helpers: usize,
}

impl Pool {
    pub fn new(helpers: usize) -> Self {
        let state = Mutex::new(State { round: 0, job: None, left: 0 });
        let shared = Arc::new(Shared { state, go: Condvar::new(), done: Condvar::new() });
        for i in 0..helpers {
            let s = shared.clone();
            std::thread::spawn(move || {
                // Os três primeiros ficam nos núcleos rápidos, com a interface;
                // os outros dão uma ajuda a partir de qualquer um
                if i >= 3 {
                    crate::hw::use_all_cores();
                }
                let mut seen = 0;
                loop {
                    let mut st = s.state.lock().unwrap();
                    while st.round == seen {
                        st = s.go.wait(st).unwrap();
                    }
                    seen = st.round;
                    let job = st.job.expect("ronda sem trabalho");
                    drop(st);
                    unsafe { (*job)() };
                    let mut st = s.state.lock().unwrap();
                    st.left -= 1;
                    if st.left == 0 {
                        s.done.notify_one();
                    }
                }
            });
        }
        Self { shared, helpers }
    }

    /// Corre `job` em todos os ajudantes e aqui; volta quando todos acabam.
    pub fn run(&mut self, job: &(dyn Fn() + Sync)) {
        let short: *const (dyn Fn() + Sync + '_) = job;
        // Só o tempo de vida muda: ninguém o usa depois de `left` chegar a zero
        let job_ptr: Job = unsafe { std::mem::transmute(short) };
        {
            let mut st = self.shared.state.lock().unwrap();
            (st.round, st.job, st.left) = (st.round + 1, Some(job_ptr), self.helpers);
        }
        self.shared.go.notify_all();
        job();
        let mut st = self.shared.state.lock().unwrap();
        while st.left > 0 {
            st = self.shared.done.wait(st).unwrap();
        }
        st.job = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn todos_trabalham_e_esperam() {
        let mut p = Pool::new(3);
        for _ in 0..2000 {
            let (next, sum) = (AtomicUsize::new(0), AtomicUsize::new(0));
            p.run(&|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= 50 {
                    break;
                }
                sum.fetch_add(i, Ordering::Relaxed);
            });
            assert_eq!(sum.into_inner(), 1225);
        }
    }
}
