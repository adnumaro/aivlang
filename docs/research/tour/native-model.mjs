import {createHash} from 'node:crypto';
import {directory} from './model.mjs';

export function transition(read) {
  const name = directory+'native.json';
  const hash = createHash('sha256');
  for (const path of [name, directory+'native.mjs', directory+'native-model.mjs',
    ...['main.rs','manifest.rs','native.rs','runner.cpp','expression.rs','lexer.rs','form/lower.rs'].map(f=>'compiler/transition/src/'+f)]) {
    hash.update(path+'\0'+read(path)+'\0');
  }
  return {input:JSON.parse(read(name)), fingerprint:hash.digest('hex')};
}
