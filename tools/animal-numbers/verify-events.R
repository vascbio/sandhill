# Synthetic studies only. Independent individual records and R's actual tests.
library(survival)
set.seed(1845)
for(n in 10:14) {
  lookup <- outer(0:n,0:n,Vectorize(function(x,y)
    fisher.test(rbind(c(x,n-x),c(y,n-y)))$p.value<=.05))
  exact <- sum(lookup*outer(dbinom(0:n,n,.2),dbinom(0:n,n,.8)))
  sim <- mean(lookup[cbind(1+rbinom(100000,n,.2),1+rbinom(100000,n,.8))])
  cat("Fisher",n,exact,sim,"\n")
  stopifnot(abs(sim-exact)<.008)
}
for(s in list(c(.4,.75),c(.4,.4))) {
  group <- rep(1:2,each=31)
  hits <- replicate(20000,{
    t <- rexp(62,-log(s[group])/30)
    end <- pmin(30,rexp(62,-log(.9)/30))
    fit <- survdiff(Surv(ceiling(pmin(t,end)),t<=end)~group,rho=0)
    isTRUE(fit$pvalue<=.05)
  })
  cat("Log-rank",s,sum(hits),mean(hits),sd(hits)/sqrt(length(hits)),"\n")
  stopifnot(abs(mean(hits)-if(s[2]==.4) .05 else .8095)<.015)
}
