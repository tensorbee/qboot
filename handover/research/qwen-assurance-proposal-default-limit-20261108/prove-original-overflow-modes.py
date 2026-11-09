"""Independent developer oracle, not qboot runtime/compiler qualification."""
from pathlib import Path
import hashlib,json,os,subprocess,tempfile
out=Path(__file__).resolve().parent;root=out.parents[2]
source=out/'project/src/lib.rs';original=source.read_bytes();sha=lambda b:hashlib.sha256(b).hexdigest()
assert original==b'pub fn add(a: i32, b: i32) -> i32 { a + b }\n'
env=dict(os.environ,RUSTUP_TOOLCHAIN='stable')
compiler=subprocess.check_output(['rustc','--version','--verbose'],env=env,text=True)
main=b'''mod subject { include!("subject.rs"); }
fn main() {
    assert_eq!(subject::add(1, 2), 3);
    assert_eq!(subject::add(i32::MAX, 0), i32::MAX);
    assert_eq!(subject::add(i32::MIN, 0), i32::MIN);
    #[cfg(checks_enabled)] {
        assert!(std::panic::catch_unwind(|| subject::add(i32::MAX, 1)).is_err());
        assert!(std::panic::catch_unwind(|| subject::add(i32::MIN, -1)).is_err());
    }
    #[cfg(not(checks_enabled))] {
        assert_eq!(subject::add(i32::MAX, 1), i32::MIN);
        assert_eq!(subject::add(i32::MIN, -1), i32::MAX);
    }
    println!("normal, boundary, overflow and underflow expectations passed");
}
'''
(out/'overflow-mode-oracle.rs').write_bytes(main)
reports=[]
with tempfile.TemporaryDirectory(prefix='qboot-overflow-oracle-',dir='/private/tmp') as directory:
 scratch=Path(directory);(scratch/'subject.rs').write_bytes(original);(scratch/'main.rs').write_bytes(main)
 for enabled in (True,False):
  label='checked' if enabled else 'unchecked';exe=scratch/label
  argv=['rustc','-C','overflow-checks='+('yes' if enabled else 'no')]
  if enabled:argv+=['--cfg','checks_enabled']
  argv+=['main.rs','-o',str(exe)]
  compile_=subprocess.run(argv,cwd=scratch,env=env,capture_output=True,timeout=60)
  (out/(label+'-compile.stdout')).write_bytes(compile_.stdout);(out/(label+'-compile.stderr')).write_bytes(compile_.stderr)
  assert compile_.returncode==0
  run=subprocess.run([str(exe)],cwd=scratch,capture_output=True,timeout=10)
  (out/(label+'-run.stdout')).write_bytes(run.stdout);(out/(label+'-run.stderr')).write_bytes(run.stderr)
  assert run.returncode==0
  assert run.stdout==b'normal, boundary, overflow and underflow expectations passed\n'
  assert source.read_bytes()==original and (scratch/'subject.rs').read_bytes()==original
  reports.append({'mode':label,'argv':argv,'compile_exit':compile_.returncode,'run_exit':run.returncode,'original_source_sha256':sha(original),'source_unchanged':True,'executable_sha256':sha(exe.read_bytes())})
assert not scratch.exists() and source.read_bytes()==original
result={'compiler':compiler,'oracle_sha256':sha(main),'modes':reports,'temporary_copy_removed':True,'independent_conclusion':'The exact existing primitive addition source satisfies the synthetic conditional overflow contract in both explicit compiler modes. The critic inference that a+b itself requires replacement is disproved. Missing task-level execution configuration is still a valid separate gap.','limitations':['Independent developer-authored assessment, not model-authored qualification or target repair','Host compiler control on trusted original testkit source; no claim of a confined qboot general-compiler backend','No whole-feature implementation or accepted task/assurance proposal']}
(out/'overflow-mode-proof.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result))
